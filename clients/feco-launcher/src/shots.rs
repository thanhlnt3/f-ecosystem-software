//! Ảnh chụp màn hình của app cho trang giới thiệu trong VietLauncher: lấy từ máy chủ V-Eco (cùng
//! dữ liệu với trang Store trên web), chỉ nhận địa chỉ trên chính máy chủ, giới hạn dung lượng và
//! kích thước, giải mã PNG, JPEG, WebP rồi thu nhỏ để hiển thị.

use url::Url;

/// Số ảnh tối đa tải cho một app.
pub const MAX_SHOTS: usize = 8;
/// Dung lượng tối đa của một tệp ảnh.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Cạnh dài nhất sau khi thu nhỏ (đủ nét cho khung xem lớn).
pub const MAX_SIDE: u32 = 1600;
/// Kích thước ảnh gốc tối đa được giải mã (chặn ảnh "bom giải nén").
const MAX_SOURCE_SIDE: u32 = 8192;

/// Ảnh đã giải mã: rộng, cao, điểm ảnh RGBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Địa chỉ ảnh dùng được: tương đối thì ghép với máy chủ; tuyệt đối thì phải cùng nguồn
/// (scheme, host, cổng) với máy chủ. Ảnh từ trang ngoài bị bỏ qua.
pub fn resolve(server: &Url, raw: &str) -> Option<Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let url = server.join(raw).ok()?;
    if url.origin() != server.origin() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(url)
}

/// Danh sách ảnh trong trả lời `GET /v1/catalog/{id}` (trường `screenshots`), đã lọc theo
/// [`resolve`] và giới hạn [`MAX_SHOTS`].
pub fn parse_catalog_shots(body: &serde_json::Value, server: &Url) -> Vec<Url> {
    body["screenshots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .filter_map(|s| resolve(server, s))
        .take(MAX_SHOTS)
        .collect()
}

/// Giải mã PNG, JPEG hoặc WebP và thu nhỏ để cạnh dài nhất không quá [`MAX_SIDE`]. Ảnh hỏng, quá
/// lớn hoặc định dạng khác trả `None`.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let format = image::guess_format(bytes).ok()?;
    if !matches!(
        format,
        image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
    ) {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width().max(img.height()) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    Some(Decoded {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        rgba: rgba.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Url {
        Url::parse("https://store.example/").unwrap()
    }

    /// Chỉ nhận ảnh trên chính máy chủ (như trang web), bỏ ảnh từ trang ngoài.
    #[test]
    fn only_server_images() {
        let s = server();
        assert_eq!(
            resolve(&s, "/static/shots/a.png").unwrap().as_str(),
            "https://store.example/static/shots/a.png"
        );
        assert!(resolve(&s, "https://store.example/upcoming/x/shots/0").is_some());
        assert!(resolve(&s, "https://evil.example/a.png").is_none());
        assert!(resolve(&s, "http://store.example/a.png").is_none());
        assert!(resolve(&s, "https://u:p@store.example/a.png").is_none());
        assert!(resolve(&s, "  ").is_none());
        let body = serde_json::json!({
            "screenshots": ["/a.png", "https://evil.example/b.png", 3, "/c.webp"]
        });
        let urls: Vec<String> = parse_catalog_shots(&body, &s)
            .into_iter()
            .map(|u| u.to_string())
            .collect();
        assert_eq!(
            urls,
            [
                "https://store.example/a.png",
                "https://store.example/c.webp"
            ]
        );
        let many = serde_json::json!({ "screenshots": vec!["/a.png"; 20] });
        assert_eq!(parse_catalog_shots(&many, &s).len(), MAX_SHOTS);
        assert!(parse_catalog_shots(&serde_json::json!({}), &s).is_empty());
    }

    fn encode(format: image::ImageFormat, w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([10, 120, 110]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }

    /// PNG và JPEG giải mã được; ảnh lớn được thu nhỏ giữ tỉ lệ; dữ liệu hỏng thì bỏ qua.
    #[test]
    fn decodes_and_shrinks() {
        let png = decode(&encode(image::ImageFormat::Png, 40, 25)).unwrap();
        assert_eq!((png.width, png.height), (40, 25));
        assert_eq!(png.rgba.len(), 40 * 25 * 4);
        let big = decode(&encode(image::ImageFormat::Jpeg, 3200, 2000)).unwrap();
        assert_eq!((big.width, big.height), (1600, 1000));
        assert!(decode(b"not an image").is_none());
        assert!(decode(&[0x89, b'P', b'N', b'G', 0, 0]).is_none());
    }
}
