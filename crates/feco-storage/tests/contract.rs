//! Bộ test hợp đồng của `Store` (design B9): chạy với `FsStore` luôn, và với `BlobStore` trên
//! Azurite khi có `FECO_TEST_AZURITE=1` (`scripts/azurite.sh up` in các biến cần đặt).

use std::io;
use std::sync::Arc;

use bytes::Bytes;
use feco_storage::{
    sha256_hex, BlobStore, Error, Fault, FaultyStore, FsStore, PrefixedStore, PutOptions, Sas,
    Source, Store, CACHE_IMMUTABLE, CACHE_NO_CACHE,
};
use futures::TryStreamExt;

/// Tiền tố riêng cho mỗi lần chạy, để chạy lại trên cùng Azurite không đụng dữ liệu cũ.
fn run_prefix() -> String {
    format!(
        "run-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    )
}

fn opts() -> PutOptions {
    PutOptions::default()
}

/// Nội dung `len` byte, không lặp theo khối 4 MiB (để phát hiện ghép khối sai thứ tự).
fn payload(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i * 31 + i / 4096) % 251) as u8)
        .collect()
}

/// Hợp đồng chung. `p` là tiền tố của lần chạy.
async fn contract(store: &dyn Store, p: &str) {
    // Không có.
    let missing = format!("{p}/metadata/9.root.json");
    assert!(store.get(&missing).await.unwrap().is_none());
    assert!(store.get_stream(&missing).await.unwrap().is_none());
    assert!(store.head(&missing).await.unwrap().is_none());
    assert!(!store.exists(&missing).await.unwrap());

    // put_new: ghi một lần; lần hai bị từ chối, nội dung giữ nguyên.
    let root = format!("{p}/metadata/1.root.json");
    let meta = store
        .put_new(&root, Source::from(b"root v1".to_vec()), &opts())
        .await
        .unwrap();
    assert_eq!(meta.len, 7);
    assert_eq!(
        meta.sha256.as_deref(),
        Some(sha256_hex(b"root v1").as_str())
    );
    assert!(!meta.etag.is_empty());
    assert_eq!(store.get(&root).await.unwrap().unwrap(), &b"root v1"[..]);
    let again = store
        .put_new(&root, Source::from(b"root v2".to_vec()), &opts())
        .await;
    assert!(matches!(again, Err(Error::AlreadyExists(_))), "{again:?}");
    assert_eq!(store.get(&root).await.unwrap().unwrap(), &b"root v1"[..]);
    let head = store.head(&root).await.unwrap().unwrap();
    assert_eq!((head.len, &head.etag), (7, &meta.etag));

    // SHA-256 cho trước mà nội dung khác: không ghi gì.
    let bad = format!("{p}/targets/bad.zip");
    let e = store
        .put_new(
            &bad,
            Source::from(b"abc".to_vec()),
            &PutOptions {
                sha256: Some(sha256_hex(b"xyz")),
                ..Default::default()
            },
        )
        .await;
    assert!(matches!(e, Err(Error::Sha256Mismatch { .. })), "{e:?}");
    assert!(!store.exists(&bad).await.unwrap());
    let good = store
        .put_new(
            &bad,
            Source::from(b"abc".to_vec()),
            &PutOptions {
                sha256: Some(sha256_hex(b"abc").to_uppercase()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(good.len, 3);

    // put_replace: đúng ETag thì thay; ETag cũ bị từ chối; không có thì NotFound.
    let ts = format!("{p}/metadata/timestamp.json");
    let v1 = store
        .put_new(&ts, Source::from(b"{\"v\":1}".to_vec()), &opts())
        .await
        .unwrap();
    let v2 = store
        .put_replace(&ts, Bytes::from_static(b"{\"v\":2}"), &v1.etag, &opts())
        .await
        .unwrap();
    assert_ne!(v1.etag, v2.etag);
    assert_eq!(store.get(&ts).await.unwrap().unwrap(), &b"{\"v\":2}"[..]);
    let stale = store
        .put_replace(&ts, Bytes::from_static(b"{\"v\":3}"), &v1.etag, &opts())
        .await;
    assert!(matches!(stale, Err(Error::Changed(_))), "{stale:?}");
    assert_eq!(store.get(&ts).await.unwrap().unwrap(), &b"{\"v\":2}"[..]);
    let none = store
        .put_replace(
            &format!("{p}/metadata/khong-co.json"),
            Bytes::from_static(b"x"),
            &v2.etag,
            &opts(),
        )
        .await;
    assert!(
        matches!(none, Err(Error::NotFound(_)) | Err(Error::Changed(_))),
        "{none:?}"
    );

    // put: ghi mới hoặc thay không điều kiện; SHA-256 sai thì giữ nội dung cũ.
    let draft = format!("{p}/app/1.0.0/app-1.0.0-windows.zip");
    let d1 = store
        .put(&draft, Source::from(b"draft 1".to_vec()), &opts())
        .await
        .unwrap();
    let d2 = store
        .put(&draft, Source::from(b"draft 22".to_vec()), &opts())
        .await
        .unwrap();
    assert_eq!(d2.len, 8);
    assert_ne!(d1.etag, d2.etag);
    assert_eq!(store.get(&draft).await.unwrap().unwrap(), &b"draft 22"[..]);
    let e = store
        .put(
            &draft,
            Source::from(b"draft 3".to_vec()),
            &PutOptions {
                sha256: Some(sha256_hex(b"other")),
                ..Default::default()
            },
        )
        .await;
    assert!(matches!(e, Err(Error::Sha256Mismatch { .. })), "{e:?}");
    assert_eq!(store.get(&draft).await.unwrap().unwrap(), &b"draft 22"[..]);

    // Tệp lớn qua nhiều khối, đọc lại theo luồng.
    let big = payload(9 * 1024 * 1024 + 123);
    let big_path = format!("{p}/targets/big.zip");
    let meta = store
        .put_new(&big_path, Source::from(big.clone()), &opts())
        .await
        .unwrap();
    assert_eq!(meta.len, big.len() as u64);
    assert_eq!(meta.sha256.as_deref(), Some(sha256_hex(&big).as_str()));
    let chunks: Vec<Bytes> = store
        .get_stream(&big_path)
        .await
        .unwrap()
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    assert!(chunks.len() > 1, "đọc theo luồng, không gom một lần");
    assert_eq!(chunks.concat(), big);

    // Đọc tiếp từ một byte (tải tiếp sau khi bị ngắt), kể cả giữa một khối.
    for offset in [0, 1, 256 * 1024 + 7, 5 * 1024 * 1024 + 3, big.len() - 1] {
        let rest: Vec<Bytes> = store
            .get_stream_from(&big_path, offset as u64)
            .await
            .unwrap()
            .unwrap()
            .try_collect()
            .await
            .unwrap();
        assert_eq!(rest.concat(), &big[offset..], "offset {offset}");
    }
    assert!(store
        .get_stream_from(&missing, 3)
        .await
        .unwrap()
        .is_none());

    // Ghi từ tệp trên đĩa.
    let tmp = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(tmp.path(), b"from file").unwrap();
    let from_file = format!("{p}/targets/file.zip");
    store
        .put_new(&from_file, Source::File(tmp.path().to_path_buf()), &opts())
        .await
        .unwrap();
    assert_eq!(
        store.get(&from_file).await.unwrap().unwrap(),
        &b"from file"[..]
    );

    // Scenario "Tải lên bị ngắt": luồng lỗi giữa chừng thì tệp không hiện ra; ghi lại được.
    let cut = format!("{p}/targets/cut.zip");
    let first = Bytes::from(payload(5 * 1024 * 1024));
    let parts: Vec<io::Result<Bytes>> = vec![
        Ok(first.clone()),
        Err(io::Error::new(
            io::ErrorKind::ConnectionReset,
            "mất kết nối",
        )),
    ];
    let e = store
        .put_new(
            &cut,
            Source::Stream(Box::pin(futures::stream::iter(parts))),
            &opts(),
        )
        .await;
    assert!(e.is_err());
    assert!(!store.exists(&cut).await.unwrap(), "tải dở không thành tệp");
    assert!(store.get(&cut).await.unwrap().is_none());
    store
        .put_new(&cut, Source::Bytes(first.clone()), &opts())
        .await
        .unwrap();
    assert_eq!(store.get(&cut).await.unwrap().unwrap(), first);

    // Chép trong cùng kho.
    let copy = format!("{p}/targets/copy.zip");
    let meta = store
        .copy_from(store, &from_file, &copy, &opts())
        .await
        .unwrap();
    assert_eq!(meta.len, 9);
    assert_eq!(store.get(&copy).await.unwrap().unwrap(), &b"from file"[..]);
    let dup = store.copy_from(store, &from_file, &copy, &opts()).await;
    assert!(matches!(dup, Err(Error::AlreadyExists(_))), "{dup:?}");
    let gone = store
        .copy_from(
            store,
            &format!("{p}/targets/khong-co.zip"),
            &format!("{p}/x.zip"),
            &opts(),
        )
        .await;
    assert!(matches!(gone, Err(Error::NotFound(_))), "{gone:?}");

    // Liệt kê theo tiền tố, đã sắp xếp, gồm thư mục con.
    let all = store.list(&format!("{p}/")).await.unwrap();
    assert_eq!(
        all,
        [
            format!("{p}/app/1.0.0/app-1.0.0-windows.zip"),
            format!("{p}/metadata/1.root.json"),
            format!("{p}/metadata/timestamp.json"),
            format!("{p}/targets/bad.zip"),
            format!("{p}/targets/big.zip"),
            format!("{p}/targets/copy.zip"),
            format!("{p}/targets/cut.zip"),
            format!("{p}/targets/file.zip"),
        ]
    );
    let metadata = store.list(&format!("{p}/metadata/")).await.unwrap();
    assert_eq!(metadata.len(), 2);
    let partial = store.list(&format!("{p}/targets/b")).await.unwrap();
    assert_eq!(
        partial,
        [
            format!("{p}/targets/bad.zip"),
            format!("{p}/targets/big.zip")
        ]
    );

    // Đường dẫn lạ bị từ chối ở mọi thao tác.
    for bad in ["../x", "/abs", "a//b", ".tmp", "a/../b", "a b"] {
        assert!(
            matches!(store.get(bad).await, Err(Error::InvalidPath(_))),
            "{bad}"
        );
        assert!(
            matches!(store.head(bad).await, Err(Error::InvalidPath(_))),
            "{bad}"
        );
        assert!(
            matches!(
                store
                    .put_new(bad, Source::from(b"x".to_vec()), &opts())
                    .await,
                Err(Error::InvalidPath(_))
            ),
            "{bad}"
        );
    }
    assert!(matches!(
        store.list("../").await,
        Err(Error::InvalidPath(_))
    ));
}

/// Xóa (container `files`; `FsStore`).
async fn deletes(store: &dyn Store, p: &str) {
    let path = format!("{p}/files/a.txt");
    store
        .put_new(&path, Source::from(b"a".to_vec()), &opts())
        .await
        .unwrap();
    assert!(!store
        .delete(&format!("{p}/files/khong-co.txt"))
        .await
        .unwrap());
    assert!(store.delete(&path).await.unwrap());
    assert!(!store.exists(&path).await.unwrap());
    assert!(!store.delete(&path).await.unwrap());
}

/// `FaultyStore`: lỗi sau N lần ghi, hoặc N lần ghi đầu; đọc không lỗi.
async fn faults(inner: Arc<dyn Store>, p: &str) {
    let faulty = FaultyStore::new(inner.clone(), Fault::AfterWrites(2));
    for i in 0..2 {
        faulty
            .put_new(&format!("{p}/f/{i}"), Source::from(b"x".to_vec()), &opts())
            .await
            .unwrap();
    }
    let e = faulty
        .put_new(&format!("{p}/f/2"), Source::from(b"x".to_vec()), &opts())
        .await
        .unwrap_err();
    assert!(e.is_transient(), "{e}");
    assert!(!inner.exists(&format!("{p}/f/2")).await.unwrap());
    assert_eq!(
        faulty.get(&format!("{p}/f/0")).await.unwrap().unwrap(),
        &b"x"[..]
    );
    assert_eq!(faulty.failed_writes(), 1);

    faulty.set_fault(Fault::FirstWrites(3));
    for _ in 0..3 {
        assert!(faulty
            .put_new(&format!("{p}/f/3"), Source::from(b"y".to_vec()), &opts())
            .await
            .is_err());
    }
    faulty
        .put_new(&format!("{p}/f/3"), Source::from(b"y".to_vec()), &opts())
        .await
        .unwrap();
    assert_eq!(faulty.failed_writes(), 4);
}

#[tokio::test]
async fn fs_store_contract() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsStore::new(dir.path().join("repo"));
    let p = run_prefix();
    contract(&store, &p).await;
    deletes(&store, &p).await;
    faults(Arc::new(store.clone()), &p).await;

    // Tệp tạm không bao giờ bị liệt kê, kể cả còn sót lại sau khi máy chủ chết.
    let leftover = dir
        .path()
        .join("repo")
        .join(&p)
        .join("metadata")
        .join(".tmp-1-1");
    std::fs::write(&leftover, b"x").unwrap();
    assert!(!store
        .list(&format!("{p}/metadata/"))
        .await
        .unwrap()
        .iter()
        .any(|n| n.contains(".tmp")));

    // Chép giữa hai thư mục.
    let other = FsStore::new(dir.path().join("other"));
    other
        .copy_from(
            &store,
            &format!("{p}/targets/file.zip"),
            "copied.zip",
            &opts(),
        )
        .await
        .unwrap();
    assert_eq!(
        other.get("copied.zip").await.unwrap().unwrap(),
        &b"from file"[..]
    );
}

/// Một vùng con (`PrefixedStore`) giữ đúng hợp đồng và không thấy tệp ngoài vùng.
#[tokio::test]
async fn prefixed_store_contract() {
    let dir = tempfile::tempdir().unwrap();
    let base: Arc<dyn Store> = Arc::new(FsStore::new(dir.path().join("base")));
    let store = PrefixedStore::new(base.clone(), "zone-1").unwrap();
    let p = run_prefix();
    contract(&store, &p).await;
    deletes(&store, &p).await;
    faults(Arc::new(store.clone()), &p).await;

    base.put_new("outside.txt", Source::from(&b"x"[..]), &opts())
        .await
        .unwrap();
    assert!(base
        .exists(&format!("zone-1/{p}/targets/file.zip"))
        .await
        .unwrap());
    assert!(store
        .list("")
        .await
        .unwrap()
        .iter()
        .all(|n| n.starts_with(&p)));
    assert!(matches!(
        store
            .put_new(&format!("{p}/targets/file.zip"), Source::from(&b"y"[..]), &opts())
            .await,
        Err(Error::AlreadyExists(path)) if path == format!("{p}/targets/file.zip")
    ));
    assert!(PrefixedStore::new(base, "../x").is_err());
}

/// Biến của Azurite; `None` thì bỏ qua test Blob.
fn azurite() -> Option<(url::Url, std::path::PathBuf)> {
    if std::env::var("FECO_TEST_AZURITE").ok().as_deref() != Some("1") {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
        return None;
    }
    let base = std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL");
    let dir = std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR");
    Some((url::Url::parse(&base).unwrap(), dir.into()))
}

fn blob(account: &url::Url, dir: &std::path::Path, container: &str) -> BlobStore {
    BlobStore::new(
        account.clone(),
        container,
        Sas::File(dir.join(format!("{container}.sas"))),
    )
    .unwrap()
}

#[tokio::test]
async fn blob_store_contract_on_azurite() {
    let Some((account, dir)) = azurite() else {
        return;
    };
    let tuf = blob(&account, &dir, "tuf");
    let downloads = blob(&account, &dir, "downloads");
    let files = blob(&account, &dir, "files");
    let p = run_prefix();
    contract(&tuf, &p).await;
    deletes(&files, &p).await;
    faults(
        Arc::new(blob(&account, &dir, "tuf")),
        &format!("{p}-faults"),
    )
    .await;

    // Metadata `sha256` và `Cache-Control` đọc lại được.
    let ts = format!("{p}/cache/timestamp.json");
    tuf.put_new(
        &ts,
        Source::from(b"{}".to_vec()),
        &PutOptions {
            cache_control: Some(CACHE_NO_CACHE.into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let head = tuf.head(&ts).await.unwrap().unwrap();
    assert_eq!(head.cache_control.as_deref(), Some(CACHE_NO_CACHE));
    assert_eq!(head.sha256.as_deref(), Some(sha256_hex(b"{}").as_str()));

    // Copy Blob phía máy chủ từ `downloads` sang `tuf`, kèm `Cache-Control` và SHA-256.
    let package = payload(3 * 1024 * 1024);
    let src = format!("{p}/app-a/1.0.0/windows-x64.zip");
    downloads
        .put_new(&src, Source::from(package.clone()), &opts())
        .await
        .unwrap();
    let target = format!(
        "{p}/targets/{}.app-a-1.0.0-windows-x64.zip",
        sha256_hex(&package)
    );
    let meta = tuf
        .copy_from(
            &downloads,
            &src,
            &target,
            &PutOptions {
                cache_control: Some(CACHE_IMMUTABLE.into()),
                sha256: Some(sha256_hex(&package)),
            },
        )
        .await
        .unwrap();
    assert_eq!(meta.len, package.len() as u64);
    assert_eq!(meta.sha256.as_deref(), Some(sha256_hex(&package).as_str()));
    assert_eq!(meta.cache_control.as_deref(), Some(CACHE_IMMUTABLE));
    assert_eq!(tuf.get(&target).await.unwrap().unwrap(), package);
    let dup = tuf.copy_from(&downloads, &src, &target, &opts()).await;
    assert!(matches!(dup, Err(Error::AlreadyExists(_))), "{dup:?}");
    let wrong = tuf
        .copy_from(
            &downloads,
            &src,
            &format!("{p}/targets/wrong.zip"),
            &PutOptions {
                sha256: Some(sha256_hex(b"khac")),
                ..Default::default()
            },
        )
        .await;
    assert!(
        matches!(wrong, Err(Error::Sha256Mismatch { .. })),
        "{wrong:?}"
    );

    // Quyền theo container (design B6): `downloads` và `tuf` không xóa được; lỗi không chứa SAS.
    let e = downloads.delete(&src).await.unwrap_err();
    assert!(
        matches!(
            e,
            Error::Remote {
                status: Some(403),
                ..
            }
        ),
        "{e}"
    );
    assert!(!e.is_transient());
    assert!(
        !e.to_string().contains("sig=") || e.to_string().contains("sig=***"),
        "{e}"
    );
    assert!(tuf.delete(&ts).await.is_err());

    // SAS được đọc lại khi tệp đổi: SAS hỏng thì lỗi rõ ràng, trả lại thì dùng tiếp.
    let sas_dir = tempfile::tempdir().unwrap();
    let sas_file = sas_dir.path().join("tuf.sas");
    let good = std::fs::read_to_string(dir.join("tuf.sas")).unwrap();
    std::fs::write(&sas_file, &good).unwrap();
    let moving = BlobStore::new(account.clone(), "tuf", Sas::File(sas_file.clone())).unwrap();
    assert!(moving.exists(&ts).await.unwrap());
    assert!(moving.sas_expires_at().unwrap().is_some());
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&sas_file, "se=2020-01-01T00%3A00Z&sp=r&sig=old").unwrap();
    let e = moving.exists(&ts).await.unwrap_err();
    assert!(e.to_string().contains("hết hạn"), "{e}");
    assert!(!e.to_string().contains("sig=old"), "{e}");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&sas_file, &good).unwrap();
    assert!(moving.exists(&ts).await.unwrap());
}
