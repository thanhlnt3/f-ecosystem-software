//! `veco-tuf` dòng lệnh với kho trên Blob (thay đổi blob-storage-for-distribution, design B3.2, B7):
//! chỉ lệnh `status` đọc được kho qua `--repo https://…/<container> --sas-file`; lệnh ghi bị từ
//! chối kèm hướng dẫn dùng hàng đợi ký. Phần đọc thật chạy trên Azurite khi có
//! `FECO_TEST_AZURITE=1` (`scripts/azurite.sh up`).

use std::path::Path;
use std::process::{Command, Output};

fn feco_tuf(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_veco-tuf"))
        .args(args)
        .output()
        .expect("chạy veco-tuf")
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

#[test]
fn write_commands_refuse_a_blob_repo() {
    let repo = "https://example.blob.core.windows.net/tuf";
    for args in [
        vec![
            "publish", "--repo", repo, "--file", "x.zip", "--name", "x.zip",
        ],
        vec!["revoke", "--repo", repo, "--name", "x.zip", "--reason", "r"],
        vec!["refresh", "--repo", repo, "--sign", "s.pk8,t.pk8"],
        vec!["init", "--repo", repo, "--root", "a", "--targets", "t"],
    ] {
        let out = feco_tuf(&args);
        assert!(!out.status.success(), "{args:?}");
        let err = text(&out.stderr);
        assert!(err.contains("chỉ đọc được"), "{args:?}: {err}");
        assert!(err.contains("veco-catalog tuf-enqueue"), "{err}");
        assert!(err.contains("tuf-offline"), "{err}");
    }

    let out = feco_tuf(&["status", "--repo", repo]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("--sas-file"));
}

/// Kho ở gốc container `files` của Azurite (container có quyền xóa, nên test dọn được trước và
/// sau): dựng và phát hành bằng thư viện như máy chủ, rồi `veco-tuf status` đọc qua SAS.
#[cfg(feature = "blob")]
#[tokio::test]
async fn status_reads_a_blob_repo_with_a_sas_file() {
    use feco_tuf::feco_storage::{BlobStore, Sas, Store};
    use feco_tuf::{keys, Expiry, InitKeys, Repo, TargetMeta};
    use jiff::Timestamp;
    use std::sync::Arc;

    if std::env::var("FECO_TEST_AZURITE").ok().as_deref() != Some("1") {
        eprintln!("bỏ qua: đặt FECO_TEST_AZURITE=1 (xem scripts/azurite.sh) để chạy với Blob");
        return;
    }
    let base = std::env::var("FECO_TEST_BLOB_BASE_URL").expect("FECO_TEST_BLOB_BASE_URL");
    let sas_dir = std::env::var("FECO_TEST_BLOB_SAS_DIR").expect("FECO_TEST_BLOB_SAS_DIR");
    let sas_file = Path::new(&sas_dir).join("files.sas");
    let url = format!("{base}/files");
    let (account, container) = BlobStore::split_container_url(&url).unwrap();
    let store: Arc<dyn Store> =
        Arc::new(BlobStore::new(account, container, Sas::File(sas_file.clone())).unwrap());
    let clean = || async {
        for prefix in ["metadata/", "targets/"] {
            for path in store.list(prefix).await.unwrap() {
                store.delete(&path).await.unwrap();
            }
        }
    };
    clean().await;

    let tmp = tempfile::tempdir().unwrap();
    let key = |name: &str| tmp.path().join(format!("{name}.pk8"));
    for name in ["root-1", "root-2", "targets", "snapshot", "timestamp"] {
        keys::generate(&key(name)).await.unwrap();
    }
    let public = |name: &str| {
        let path = key(name);
        async move {
            keys::public_key(keys::source(&path).as_ref())
                .await
                .unwrap()
        }
    };
    let init = InitKeys {
        root: vec![public("root-1").await, public("root-2").await],
        root_threshold: 2,
        targets: vec![public("targets").await],
        snapshot: vec![public("snapshot").await],
        timestamp: vec![public("timestamp").await],
    };
    let signers = |names: &[&str]| -> Vec<Box<dyn tough::key_source::KeySource>> {
        names.iter().map(|n| keys::source(key(n))).collect()
    };
    let repo = Repo::on_store(store.clone());
    repo.init(
        &init,
        &signers(&["root-1", "root-2", "targets", "snapshot", "timestamp"]),
        Expiry::default(),
        Timestamp::now(),
    )
    .await
    .unwrap();
    let file = tmp.path().join("pkg.zip");
    std::fs::write(&file, b"Notes 1.0.0").unwrap();
    let name = "notes-1.0.0-windows-x64.zip";
    repo.publish(
        &file,
        name,
        &TargetMeta {
            app: "notes".into(),
            version: "1.0.0".into(),
            platform: "windows-x64".into(),
            ..Default::default()
        },
        &signers(&["targets", "snapshot", "timestamp"]),
        Expiry::default(),
        Timestamp::now(),
    )
    .await
    .unwrap();

    let sas = sas_file.to_string_lossy().into_owned();
    let out = feco_tuf(&["status", "--repo", &url, "--sas-file", &sas]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        stdout.contains("xác minh OK: root v1, targets v2"),
        "{stdout}"
    );
    assert!(stdout.contains(name), "{stdout}");
    assert!(!stdout.contains("sig="), "không in SAS");

    // SAS sai: lỗi rõ ràng, không lộ SAS.
    let bad = tmp.path().join("bad.sas");
    std::fs::write(&bad, "sv=2022-11-02&se=2000-01-01T00%3A00Z&sp=r&sig=bimat").unwrap();
    let out = feco_tuf(&[
        "status",
        "--repo",
        &url,
        "--sas-file",
        &bad.to_string_lossy(),
    ]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("SAS"), "{err}");
    assert!(!err.contains("bimat"), "{err}");

    clean().await;
}
