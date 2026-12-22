//! Chuyển một luồng Kratos (JSON) thành dữ liệu hiển thị.
//!
//! - Mỗi nhóm phương thức (mật khẩu, TOTP, mã khôi phục, passkey...) là một biểu mẫu
//!   riêng; các nút thuộc nhóm `default` (token CSRF, định danh) có mặt trong mọi biểu mẫu.
//! - Thông báo được dịch sang tiếng Việt theo mã của Kratos. Ở giao diện tiếng Anh,
//!   văn bản gốc của Kratos (vốn là tiếng Anh) được giữ nguyên.

use serde_json::Value;

use crate::{i18n::Lang, kratos::FlowKind};

/// Mã thông báo của Kratos dùng trong V-Eco.
pub mod ids {
    pub const CREDENTIALS_INVALID: i64 = 4000006;
    pub const DUPLICATE_IDENTIFIER: i64 = 4000007;
    pub const PASSWORD_TOO_SHORT: i64 = 4000032;
    pub const PASSWORD_BREACHED: i64 = 4000034;
}

/// Thứ tự các nhóm trên trang.
const GROUP_ORDER: &[&str] = &[
    "password",
    "profile",
    "code",
    "totp",
    "lookup_secret",
    "webauthn",
    "oidc",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    /// `error`, `info` hoặc `success`.
    pub kind: String,
    pub text: String,
}

impl Msg {
    pub fn error(text: impl Into<String>) -> Self {
        Msg {
            kind: "error".into(),
            text: text.into(),
        }
    }
    pub fn info(text: impl Into<String>) -> Self {
        Msg {
            kind: "info".into(),
            text: text.into(),
        }
    }
    pub fn success(text: impl Into<String>) -> Self {
        Msg {
            kind: "success".into(),
            text: text.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub input_type: String,
    pub label: String,
    pub value: String,
    pub required: bool,
    pub autocomplete: String,
    pub messages: Vec<Msg>,
    /// Khác rỗng thì hiển thị dạng danh sách chọn.
    pub options: Vec<SelectOption>,
}

#[derive(Debug, Clone)]
pub struct Button {
    pub name: String,
    pub value: String,
    pub label: String,
    /// `submit`, hoặc `button` cho nút chạy JavaScript (passkey).
    pub button_type: String,
    /// Mã JavaScript Kratos cung cấp cho nút passkey.
    pub onclick: String,
}

#[derive(Debug, Clone)]
pub struct Script {
    pub src: String,
    pub id: String,
    pub integrity: String,
    pub crossorigin: String,
    pub referrerpolicy: String,
    pub is_async: bool,
}

/// Một đoạn chữ Kratos muốn hiện, ví dụ khóa bí mật TOTP hoặc danh sách mã khôi phục.
#[derive(Debug, Clone)]
pub struct TextNode {
    pub id: String,
    pub label: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FormGroup {
    pub group: String,
    pub title: String,
    /// Một dòng giải thích nhóm, hiện dưới tiêu đề ở trang cài đặt tài khoản.
    pub desc: String,
    pub action: String,
    pub hidden: Vec<(String, String)>,
    pub fields: Vec<Field>,
    pub buttons: Vec<Button>,
    pub images: Vec<String>,
    pub texts: Vec<TextNode>,
}

#[derive(Debug, Clone)]
pub struct FlowView {
    pub kind: FlowKind,
    pub title: String,
    pub messages: Vec<Msg>,
    pub forms: Vec<FormGroup>,
    pub scripts: Vec<Script>,
    /// Màn đăng nhập (bước đầu, không phải bước hai) hoặc đăng ký: bố cục gọn, một nút chính,
    /// "hoặc" rồi nút tài khoản bên ngoài.
    pub entry: bool,
}

impl FlowView {
    /// Màn đăng nhập bước đầu: liên kết "Quên mật khẩu?" nằm cạnh ô mật khẩu.
    pub fn is_login(&self) -> bool {
        self.entry && self.kind == FlowKind::Login
    }

    /// Trang cài đặt tài khoản: dựng trong khung khu tài khoản (menu bên, mỗi nhóm một thẻ).
    pub fn is_settings(&self) -> bool {
        self.kind == FlowKind::Settings
    }
}

pub fn title(lang: Lang, kind: FlowKind, aal2: bool) -> &'static str {
    lang.t(match kind {
        FlowKind::Login if aal2 => "flow.login_aal2",
        FlowKind::Login => "flow.login",
        FlowKind::Registration => "flow.registration",
        FlowKind::Verification => "flow.verification",
        FlowKind::Recovery => "flow.recovery",
        FlowKind::Settings => "flow.settings",
    })
}

/// Dịch một thông báo của Kratos. Ở tiếng Anh, tiếng Nhật (chưa có bản dịch thông báo của Kratos)
/// hoặc khi chưa có bản dịch, giữ văn bản gốc tiếng Anh.
pub fn translate(lang: Lang, id: i64, text: &str) -> String {
    if lang != Lang::Vi {
        return text.to_owned();
    }
    let vi = match id {
        // Nhãn
        1010001 => "Đăng nhập",
        1010022 => "Đăng nhập",
        1040001 => "Đăng ký",
        1050005 => "Mã QR cho ứng dụng xác thực",
        1050017 => "Khóa bí mật (nếu không quét được mã QR)",
        1050008 => "Tạo mã khôi phục mới",
        1050009 => "Hiện mã khôi phục",
        1050010 => "Lưu các mã khôi phục này",
        1050011 => "Xác nhận đã lưu mã khôi phục",
        1050012 => "Thêm passkey",
        1050013 => "Tên passkey",
        1050014 => "Đã bật mã khôi phục",
        1050015 => "Các mã khôi phục của bạn (mỗi mã dùng một lần)",
        1050016 => "Tắt ứng dụng xác thực",
        1050018 => "Đã bật mã khôi phục",
        1070001 => "Mật khẩu",
        1070003 => "Lưu",
        1070004 => "Email",
        1070005 => "Gửi",
        1070006 => "Mã xác thực",
        1070007 => "Email",
        1070009 => "Tiếp tục",
        1070011 => "Gửi lại mã",
        1070013 => "Mã",
        1010006 => "Mã xác thực",
        1010009 => "Dùng mã xác thực",
        1010010 => "Dùng mã khôi phục",
        1010015 => "Mã khôi phục",
        // Thông tin
        1010004 => "Hãy hoàn tất bước xác thực thứ hai.",
        1050001 => "Đã lưu thay đổi.",
        1060001 => "Bạn đã khôi phục tài khoản. Hãy đặt mật khẩu mới trong vòng 15 phút.",
        1060003 => "Nếu email này có tài khoản V-Eco, chúng tôi đã gửi mã khôi phục tới đó. Mã có hạn 30 phút.",
        1080001 | 1080003 => "Chúng tôi đã gửi email chứa liên kết xác minh. Liên kết có hạn 24 giờ.",
        1080002 => "Bạn đã xác minh email thành công.",
        // Lỗi
        ids::CREDENTIALS_INVALID => "Email hoặc mật khẩu không đúng.",
        ids::PASSWORD_BREACHED => "Mật khẩu này đã xuất hiện trong các vụ rò rỉ dữ liệu. Hãy chọn mật khẩu khác.",
        ids::PASSWORD_TOO_SHORT => "Mật khẩu phải dài ít nhất 10 ký tự.",
        4000002 => "Trường này là bắt buộc.",
        4000008 => "Mã xác thực không đúng.",
        4000016 => "Mã khôi phục không đúng.",
        4000031 => "Mật khẩu quá giống email. Hãy chọn mật khẩu khác.",
        4000012 => "Mã khôi phục này đã được dùng.",
        4060004 => "Liên kết hoặc mã khôi phục không hợp lệ hoặc đã được dùng.",
        4060005 => "Phiên khôi phục đã hết hạn. Hãy yêu cầu mã mới.",
        4070005 => "Liên kết xác minh không hợp lệ hoặc đã được dùng.",
        4070006 => "Mã xác minh không hợp lệ hoặc đã được dùng.",
        _ => return text.to_owned(),
    };
    vi.to_owned()
}

/// Nhãn và thông báo của đăng nhập bằng Google/GitHub, có tên nhà cung cấp trong `context`
/// (thay đổi oidc-login-and-token-reuse, design O3). Bốn thứ tiếng; id khác thì như [`translate`].
pub fn translate_with(lang: Lang, id: i64, text: &str, context: &Value) -> String {
    let p = context["provider"].as_str().unwrap_or_default();
    let email = context["duplicate_identifier"].as_str().unwrap_or_default();
    match (id, lang) {
        (1010002, Lang::Vi) => format!("Đăng nhập bằng {p}"),
        (1010002, Lang::Ja) => format!("{p} でログイン"),
        (1010002, Lang::Fr) => format!("Se connecter avec {p}"),
        (1040002, Lang::Vi) => format!("Đăng ký bằng {p}"),
        (1040002, Lang::Ja) => format!("{p} で登録"),
        (1040002, Lang::Fr) => format!("S'inscrire avec {p}"),
        (1010016, Lang::Vi) => format!(
            "Email {email} đã có tài khoản V-Eco. Hãy đăng nhập bằng cách bạn vẫn dùng để liên kết {p} với tài khoản này; lần sau bạn đăng nhập bằng {p} được ngay."
        ),
        (1010016, Lang::En) => format!(
            "The email {email} already has an V-Eco account. Sign in the way you usually do to link {p} to that account; next time you can sign in with {p} directly."
        ),
        (1010016, Lang::Ja) => format!(
            "メールアドレス {email} には既に V-Eco アカウントがあります。いつもの方法でログインすると {p} がこのアカウントに連携され、次回から {p} でログインできます。"
        ),
        (1010016, Lang::Fr) => format!(
            "L'adresse {email} a déjà un compte V-Eco. Connectez-vous comme d'habitude pour lier {p} à ce compte ; la prochaine fois, vous pourrez vous connecter directement avec {p}."
        ),
        (4000027, Lang::Vi) => "Đã có tài khoản dùng email này.".into(),
        (4000027, Lang::Ja) => "このメールアドレスのアカウントは既に存在します。".into(),
        (4000027, Lang::Fr) => "Un compte existe déjà avec cette adresse e-mail.".into(),
        _ => translate(lang, id, text),
    }
}

fn label_of(lang: Lang, node: &Value) -> String {
    let label = &node["meta"]["label"];
    let text = label["text"].as_str().unwrap_or_default();
    // Nhãn 1070002 là tiêu đề lấy từ schema danh tính.
    match label["id"].as_i64() {
        Some(1070002) | None => schema_label(lang, text),
        Some(id) => translate_with(lang, id, text, &label["context"]),
    }
}

/// Tiêu đề trường trong schema danh tính được viết bằng tiếng Việt; dịch sang tiếng Anh/Nhật.
fn schema_label(lang: Lang, text: &str) -> String {
    match (lang, text) {
        (Lang::Fr, "Tên hiển thị") => "Nom affiché".into(),
        (Lang::Fr, "Ngôn ngữ") => "Langue".into(),
        (Lang::Fr, "Ảnh đại diện (URL)") => "Photo de profil (URL)".into(),
        (Lang::Fr, "Múi giờ") => "Fuseau horaire".into(),
        (Lang::Fr, "Số điện thoại") => "Numéro de téléphone".into(),
        (Lang::Fr, "Tên trên hóa đơn") => "Nom de facturation".into(),
        (Lang::Fr, "Mã số thuế") => "Numéro fiscal".into(),
        (Lang::Fr, "Địa chỉ xuất hóa đơn") => "Adresse de facturation".into(),
        (Lang::Ja, "Tên hiển thị") => "表示名".into(),
        (Lang::Ja, "Ngôn ngữ") => "言語".into(),
        (Lang::Ja, "Ảnh đại diện (URL)") => "プロフィール画像 (URL)".into(),
        (Lang::Ja, "Múi giờ") => "タイムゾーン".into(),
        (Lang::Ja, "Số điện thoại") => "電話番号".into(),
        (Lang::Ja, "Tên trên hóa đơn") => "請求先の名前".into(),
        (Lang::Ja, "Mã số thuế") => "税番号".into(),
        (Lang::Ja, "Địa chỉ xuất hóa đơn") => "請求先住所".into(),
        (Lang::En, "Tên hiển thị") => "Display name".into(),
        (Lang::En, "Ngôn ngữ") => "Language".into(),
        (Lang::En, "Ảnh đại diện (URL)") => "Profile picture (URL)".into(),
        (Lang::En, "Múi giờ") => "Time zone".into(),
        (Lang::En, "Số điện thoại") => "Phone number".into(),
        (Lang::En, "Tên trên hóa đơn") => "Billing name".into(),
        (Lang::En, "Mã số thuế") => "Tax code".into(),
        (Lang::En, "Địa chỉ xuất hóa đơn") => "Billing address".into(),
        _ => text.to_owned(),
    }
}

fn messages_of(lang: Lang, v: &Value) -> Vec<Msg> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|m| Msg {
            kind: m["type"].as_str().unwrap_or("info").to_owned(),
            text: translate_with(
                lang,
                m["id"].as_i64().unwrap_or_default(),
                m["text"].as_str().unwrap_or_default(),
                &m["context"],
            ),
        })
        .collect()
}

fn value_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn group_title(lang: Lang, group: &str) -> String {
    match group {
        "password" | "profile" | "totp" | "lookup_secret" | "webauthn" | "code" | "oidc" => {
            lang.t(&format!("group.{group}")).to_owned()
        }
        _ => String::new(),
    }
}

fn group_desc(lang: Lang, group: &str) -> String {
    lang.t(match group {
        "profile" => "settings.desc.profile",
        "password" => "settings.desc.password",
        "totp" => "settings.desc.totp",
        "lookup_secret" => "settings.desc.lookup_secret",
        "webauthn" => "settings.desc.webauthn",
        "code" => "settings.desc.code",
        "oidc" => "settings.desc.oidc",
        _ => return String::new(),
    })
    .to_owned()
}

/// Thêm một nút (không phải script) vào biểu mẫu.
fn add_node(lang: Lang, form: &mut FormGroup, node: &Value) {
    let a = &node["attributes"];
    match node["type"].as_str() {
        Some("input") => {
            let name = a["name"].as_str().unwrap_or_default().to_owned();
            let input_type = a["type"].as_str().unwrap_or("text").to_owned();
            let value = value_string(&a["value"]);
            match input_type.as_str() {
                "hidden" => form.hidden.push((name, value)),
                "submit" | "button" => form.buttons.push(Button {
                    label: label_of(lang, node),
                    button_type: if input_type == "button" {
                        "button".into()
                    } else {
                        "submit".into()
                    },
                    onclick: a["onclick"].as_str().unwrap_or_default().to_owned(),
                    name,
                    value,
                }),
                _ => {
                    let options = if name == "traits.locale" {
                        [("vi", "Tiếng Việt"), ("en", "English")]
                            .into_iter()
                            .map(|(v, l)| SelectOption {
                                value: v.into(),
                                label: l.into(),
                                selected: value == v || (value.is_empty() && v == lang.code()),
                            })
                            .collect()
                    } else {
                        vec![]
                    };
                    form.fields.push(Field {
                        label: label_of(lang, node),
                        required: a["required"].as_bool().unwrap_or(false),
                        autocomplete: a["autocomplete"].as_str().unwrap_or_default().to_owned(),
                        messages: messages_of(lang, &node["messages"]),
                        name,
                        input_type,
                        value,
                        options,
                    });
                }
            }
        }
        Some("img") => {
            if let Some(src) = a["src"].as_str() {
                form.images.push(src.to_owned());
            }
        }
        Some("text") => {
            let t = &a["text"];
            // Mã khôi phục nằm trong context.secrets, khóa TOTP trong context.secret:
            // đó là dữ liệu, không được dịch.
            let lines: Vec<String> = match (
                t["context"]["secrets"].as_array(),
                t["context"]["secret"].as_str(),
            ) {
                (Some(secrets), _) => secrets
                    .iter()
                    .filter_map(|s| s["text"].as_str().map(str::to_owned))
                    .collect(),
                (None, Some(secret)) => vec![secret.to_owned()],
                (None, None) => vec![translate(
                    lang,
                    t["id"].as_i64().unwrap_or_default(),
                    t["text"].as_str().unwrap_or_default(),
                )],
            };
            form.texts.push(TextNode {
                id: a["id"].as_str().unwrap_or_default().to_owned(),
                label: label_of(lang, node),
                lines,
            });
        }
        _ => {}
    }
}

/// Dựng dữ liệu hiển thị từ một luồng. Biểu mẫu luôn gửi về chính veco-server
/// (không gửi thẳng tới Kratos), để các bước của V-Eco luôn được áp dụng.
pub fn flow_view(lang: Lang, kind: FlowKind, flow: &Value) -> FlowView {
    let id = flow["id"].as_str().unwrap_or_default();
    let ui = &flow["ui"];
    let aal2 = flow["requested_aal"] == "aal2";
    let action = format!("/{}?flow={}", kind.path(), urlencode(id));
    let nodes: Vec<&Value> = ui["nodes"].as_array().into_iter().flatten().collect();

    let scripts = nodes
        .iter()
        .filter(|n| n["type"] == "script")
        .map(|n| {
            let a = &n["attributes"];
            let s = |k: &str| a[k].as_str().unwrap_or_default().to_owned();
            Script {
                src: s("src"),
                id: s("id"),
                integrity: s("integrity"),
                crossorigin: s("crossorigin"),
                referrerpolicy: s("referrerpolicy"),
                is_async: a["async"].as_bool().unwrap_or(false),
            }
        })
        .collect();

    let default_nodes: Vec<&&Value> = nodes.iter().filter(|n| n["group"] == "default").collect();
    let mut groups: Vec<String> = nodes
        .iter()
        .filter_map(|n| n["group"].as_str())
        .filter(|g| *g != "default")
        .map(str::to_owned)
        .collect();
    groups.sort_by_key(|g| {
        GROUP_ORDER
            .iter()
            .position(|o| o == g)
            .unwrap_or(usize::MAX)
    });
    groups.dedup();

    let mut forms = Vec::new();
    for group in groups {
        let mut form = FormGroup {
            title: group_title(lang, &group),
            desc: group_desc(lang, &group),
            group: group.clone(),
            action: action.clone(),
            hidden: vec![],
            fields: vec![],
            buttons: vec![],
            images: vec![],
            texts: vec![],
        };
        for n in &default_nodes {
            // Ô "identifier" của Kratos nằm trong nhóm default nhưng chỉ thuộc biểu mẫu mật khẩu:
            // biểu mẫu tài khoản bên ngoài chỉ nhận nút ẩn (csrf_token).
            if group == "oidc" && n["attributes"]["type"] != "hidden" {
                continue;
            }
            add_node(lang, &mut form, n);
        }
        for n in nodes
            .iter()
            .filter(|n| n["group"] == group.as_str() && n["type"] != "script")
            .filter(|n| kind != FlowKind::Registration || registration_field(n))
        {
            add_node(lang, &mut form, n);
        }
        forms.push(form);
    }

    FlowView {
        kind,
        title: title(lang, kind, aal2).to_owned(),
        messages: messages_of(lang, &ui["messages"]),
        forms,
        scripts,
        entry: matches!(kind, FlowKind::Registration) || (kind == FlowKind::Login && !aal2),
    }
}

/// Thêm ô Vai trò, Tên pháp lý, Mã số thuế vào biểu mẫu đăng ký (thay đổi role-at-registration),
/// ngay trước ô mật khẩu. `error` hiện dưới ô sai. Chỉ thêm vào biểu mẫu có ô email.
pub fn add_role_fields(
    lang: Lang,
    view: &mut FlowView,
    choice: &crate::roles::RoleChoice,
    error: Option<crate::roles::RoleChoiceError>,
) {
    use crate::roles::{PlatformRole, REGISTRATION_ROLES};
    let selected = PlatformRole::parse(&choice.role).unwrap_or(PlatformRole::User);
    let msgs = |name: &str| match error {
        Some(e) if e.field() == name => vec![Msg::error(lang.t(e.key()))],
        _ => vec![],
    };
    for form in view
        .forms
        .iter_mut()
        .filter(|f| f.fields.iter().any(|x| x.name == "traits.email"))
    {
        let mut role_msgs = msgs("feco_role");
        role_msgs.push(Msg::info(lang.t("reg.role_hint")));
        let fields = [
            Field {
                name: "feco_role".into(),
                input_type: "select".into(),
                label: lang.t("reg.role").into(),
                value: selected.as_str().into(),
                required: true,
                autocomplete: String::new(),
                messages: role_msgs,
                options: REGISTRATION_ROLES
                    .iter()
                    .map(|r| SelectOption {
                        value: r.as_str().into(),
                        label: r.label(lang).into(),
                        selected: *r == selected,
                    })
                    .collect(),
            },
            Field {
                name: "feco_legal_name".into(),
                input_type: "text".into(),
                label: lang.t("reg.legal_name").into(),
                value: choice.legal_name.clone(),
                required: false,
                autocomplete: "organization".into(),
                messages: msgs("feco_legal_name"),
                options: vec![],
            },
            Field {
                name: "feco_tax_code".into(),
                input_type: "text".into(),
                label: lang.t("reg.tax_code").into(),
                value: choice.tax_code.clone(),
                required: false,
                autocomplete: String::new(),
                messages: msgs("feco_tax_code"),
                options: vec![],
            },
        ];
        let at = form
            .fields
            .iter()
            .position(|f| f.name == "password")
            .unwrap_or(form.fields.len());
        form.fields.splice(at..at, fields);
        // Thứ tự dễ điền: tên, email, mật khẩu, vai trò (kèm thông tin doanh nghiệp), ngôn ngữ.
        const ORDER: &[&str] = &[
            "traits.name",
            "traits.email",
            "password",
            "feco_role",
            "feco_legal_name",
            "feco_tax_code",
            "traits.locale",
        ];
        form.fields.sort_by_key(|f| {
            ORDER
                .iter()
                .position(|n| *n == f.name)
                .unwrap_or(ORDER.len())
        });
    }
}

/// Trang đăng ký chỉ hỏi những gì cần để tạo tài khoản; phần hồ sơ còn lại (ảnh, số
/// điện thoại, thông tin hóa đơn) điền sau ở trang cài đặt.
fn registration_field(node: &Value) -> bool {
    match node["attributes"]["name"].as_str() {
        Some(name) if name.starts_with("traits.") => {
            matches!(name, "traits.email" | "traits.name" | "traits.locale")
        }
        _ => true,
    }
}

fn urlencode(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn oidc_labels_in_four_languages() {
        let ctx = json!({"provider": "Google", "provider_id": "google", "duplicate_identifier": "lan@example.com"});
        let cases = [
            (Lang::Vi, "Đăng nhập bằng Google", "Đăng ký bằng Google"),
            (Lang::En, "Sign in with Google", "Sign up with Google"),
            (Lang::Ja, "Google でログイン", "Google で登録"),
            (
                Lang::Fr,
                "Se connecter avec Google",
                "S'inscrire avec Google",
            ),
        ];
        for (lang, sign_in, sign_up) in cases {
            assert_eq!(
                translate_with(lang, 1010002, "Sign in with Google", &ctx),
                sign_in
            );
            assert_eq!(
                translate_with(lang, 1040002, "Sign up with Google", &ctx),
                sign_up
            );
            let link = translate_with(lang, 1010016, "You tried to sign in with Google", &ctx);
            assert!(
                link.contains("lan@example.com") && link.contains("Google"),
                "{lang:?}: {link}"
            );
        }
        // Nút trong biểu mẫu lấy nhãn theo id và context của Kratos.
        let flow = json!({"id": "f", "ui": {"nodes": [
            {"type": "input", "group": "default", "attributes": {"name": "csrf_token", "type": "hidden", "value": "tok"}},
            {"type": "input", "group": "oidc", "attributes": {"name": "provider", "type": "submit", "value": "github"},
             "meta": {"label": {"id": 1010002, "text": "Sign in with GitHub", "context": {"provider": "GitHub"}}}}
        ], "messages": [{"id": 1010016, "type": "info", "text": "You tried…", "context": {"provider": "GitHub", "duplicate_identifier": "lan@example.com"}}]}});
        let view = flow_view(Lang::Vi, FlowKind::Login, &flow);
        let oidc = view
            .forms
            .iter()
            .find(|f| f.group == "oidc")
            .expect("nhóm oidc");
        assert_eq!(oidc.buttons[0].label, "Đăng nhập bằng GitHub");
        assert!(view.messages[0]
            .text
            .starts_with("Email lan@example.com đã có tài khoản V-Eco"));
    }

    /// Màn đăng ký: tên, email, mật khẩu, vai trò rồi thông tin doanh nghiệp; ngôn ngữ đi sau
    /// cùng (trang để ẩn, lấy theo ngôn ngữ đang dùng).
    #[test]
    fn registration_fields_in_filling_order() {
        let flow = json!({"id": "f", "ui": {"nodes": [
            {"type": "input", "group": "default", "attributes": {"name": "csrf_token", "type": "hidden", "value": "tok"}},
            {"type": "input", "group": "password", "attributes": {"name": "traits.email", "type": "email", "required": true}, "meta": {"label": {"id": 1070002, "text": "Email"}}},
            {"type": "input", "group": "password", "attributes": {"name": "password", "type": "password", "required": true}, "meta": {"label": {"id": 1070001, "text": "Password"}}},
            {"type": "input", "group": "password", "attributes": {"name": "traits.name", "type": "text"}, "meta": {"label": {"id": 1070002, "text": "Tên hiển thị"}}},
            {"type": "input", "group": "password", "attributes": {"name": "traits.locale", "type": "text"}, "meta": {"label": {"id": 1070002, "text": "Ngôn ngữ"}}},
            {"type": "input", "group": "password", "attributes": {"name": "method", "type": "submit", "value": "password"}, "meta": {"label": {"id": 1040001, "text": "Sign up"}}}
        ], "messages": []}});
        let mut view = flow_view(Lang::Vi, FlowKind::Registration, &flow);
        add_role_fields(
            Lang::Vi,
            &mut view,
            &crate::roles::RoleChoice::default(),
            None,
        );
        let names: Vec<&str> = view.forms[0]
            .fields
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "traits.name",
                "traits.email",
                "password",
                "feco_role",
                "feco_legal_name",
                "feco_tax_code",
                "traits.locale"
            ]
        );
        assert!(view.entry && !view.is_login());
    }

    /// Màn đăng nhập có Google: ô Email (nhóm default của Kratos) chỉ thuộc biểu mẫu mật khẩu,
    /// biểu mẫu Google chỉ có nút; bước hai (aal2) không dùng bố cục màn đăng nhập.
    #[test]
    fn login_with_google_keeps_email_in_the_password_form() {
        let flow = json!({"id": "f", "ui": {"nodes": [
            {"type": "input", "group": "oidc", "attributes": {"name": "provider", "type": "submit", "value": "google"},
             "meta": {"label": {"id": 1010002, "text": "Sign in with Google", "context": {"provider": "Google"}}}},
            {"type": "input", "group": "default", "attributes": {"name": "csrf_token", "type": "hidden", "value": "tok"}},
            {"type": "input", "group": "default", "attributes": {"name": "identifier", "type": "text", "value": ""},
             "meta": {"label": {"id": 1070004, "text": "Email"}}},
            {"type": "input", "group": "password", "attributes": {"name": "password", "type": "password"},
             "meta": {"label": {"id": 1070001, "text": "Password"}}},
            {"type": "input", "group": "password", "attributes": {"name": "method", "type": "submit", "value": "password"},
             "meta": {"label": {"id": 1010022, "text": "Sign in with password"}}}
        ], "messages": []}});
        let view = flow_view(Lang::Vi, FlowKind::Login, &flow);
        assert!(view.entry && view.is_login());
        let group = |g: &str| view.forms.iter().find(|f| f.group == g).expect(g);
        let password = group("password");
        assert_eq!(
            password
                .fields
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["identifier", "password"]
        );
        assert_eq!(password.buttons[0].label, "Đăng nhập");
        let oidc = group("oidc");
        assert!(oidc.fields.is_empty(), "{:?}", oidc.fields);
        assert_eq!(oidc.hidden, [("csrf_token".to_owned(), "tok".to_owned())]);
        assert_eq!(oidc.buttons[0].label, "Đăng nhập bằng Google");
        // Mật khẩu trước, Google sau ("hoặc" nằm giữa).
        assert_eq!(view.forms[0].group, "password");

        let mut aal2 = flow.clone();
        aal2["requested_aal"] = json!("aal2");
        assert!(!flow_view(Lang::Vi, FlowKind::Login, &aal2).entry);
    }

    use serde_json::json;

    use super::*;

    fn registration_flow_with(errors: Value) -> Value {
        json!({
            "id": "abc-123",
            "ui": {
                "messages": [],
                "nodes": [
                    {"type": "input", "group": "default", "attributes": {"name": "csrf_token", "type": "hidden", "value": "tok"}, "messages": [], "meta": {}},
                    {"type": "input", "group": "password", "attributes": {"name": "traits.email", "type": "email", "value": "lan@example.com", "required": true, "autocomplete": "email"}, "messages": [], "meta": {"label": {"id": 1070002, "text": "Email"}}},
                    {"type": "input", "group": "password", "attributes": {"name": "password", "type": "password", "required": true}, "messages": errors, "meta": {"label": {"id": 1070001, "text": "Password"}}},
                    {"type": "input", "group": "password", "attributes": {"name": "traits.locale", "type": "text"}, "messages": [], "meta": {"label": {"id": 1070002, "text": "Ngôn ngữ"}}},
                    {"type": "input", "group": "password", "attributes": {"name": "method", "type": "submit", "value": "password"}, "messages": [], "meta": {"label": {"id": 1040001, "text": "Sign up"}}}
                ]
            }
        })
    }

    #[test]
    fn form_posts_back_to_feco_not_kratos() {
        let v = flow_view(
            Lang::Vi,
            FlowKind::Registration,
            &registration_flow_with(json!([])),
        );
        assert_eq!(v.forms.len(), 1);
        assert_eq!(v.forms[0].action, "/registration?flow=abc-123");
        assert_eq!(
            v.forms[0].hidden,
            vec![("csrf_token".to_string(), "tok".to_string())]
        );
    }

    /// role-at-registration: biểu mẫu đăng ký có ô Vai trò (năm lựa chọn) trước ô mật khẩu,
    /// giữ giá trị đã nhập và hiện lỗi dưới ô sai.
    #[test]
    fn registration_form_has_role_fields() {
        use crate::roles::{RoleChoice, RoleChoiceError};
        let mut v = flow_view(
            Lang::Vi,
            FlowKind::Registration,
            &registration_flow_with(json!([])),
        );
        let choice = RoleChoice {
            role: "dev_company".into(),
            legal_name: "Công ty CP Sao Mai".into(),
            tax_code: String::new(),
        };
        add_role_fields(
            Lang::Vi,
            &mut v,
            &choice,
            Some(RoleChoiceError::TaxCodeInvalid),
        );
        let names: Vec<&str> = v.forms[0].fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "traits.email",
                "password",
                "feco_role",
                "feco_legal_name",
                "feco_tax_code",
                "traits.locale"
            ]
        );
        let field = |n: &str| v.forms[0].fields.iter().find(|f| f.name == n).unwrap();
        let role = field("feco_role");
        let options: Vec<(&str, &str, bool)> = role
            .options
            .iter()
            .map(|o| (o.value.as_str(), o.label.as_str(), o.selected))
            .collect();
        assert_eq!(
            options,
            [
                ("user", "Người dùng phổ thông", false),
                ("customer", "Khách hàng cá nhân", false),
                ("business_customer", "Khách hàng doanh nghiệp", false),
                ("developer", "Lập trình viên cá nhân", false),
                ("dev_company", "Công ty phát triển phần mềm", true),
            ]
        );
        assert_eq!(field("feco_legal_name").value, "Công ty CP Sao Mai");
        assert_eq!(field("feco_tax_code").messages[0].kind, "error");
        assert!(field("feco_legal_name").messages.is_empty());
    }

    #[test]
    fn labels_and_buttons_follow_language() {
        let flow = registration_flow_with(json!([]));
        let vi = flow_view(Lang::Vi, FlowKind::Registration, &flow);
        let labels: Vec<&str> = vi.forms[0]
            .fields
            .iter()
            .map(|f| f.label.as_str())
            .collect();
        assert_eq!(labels, ["Email", "Mật khẩu", "Ngôn ngữ"]);
        assert_eq!(vi.forms[0].buttons[0].label, "Đăng ký");
        assert_eq!(vi.title, "Đăng ký tài khoản V-Eco");

        let en = flow_view(Lang::En, FlowKind::Registration, &flow);
        let labels: Vec<&str> = en.forms[0]
            .fields
            .iter()
            .map(|f| f.label.as_str())
            .collect();
        assert_eq!(labels, ["Email", "Password", "Language"]);
        assert_eq!(en.forms[0].buttons[0].label, "Sign up");
        assert_eq!(en.title, "Create your V-Eco account");
    }

    #[test]
    fn locale_select_defaults_to_ui_language() {
        let flow = registration_flow_with(json!([]));
        let pick = |lang| {
            flow_view(lang, FlowKind::Registration, &flow).forms[0]
                .fields
                .iter()
                .find(|f| f.name == "traits.locale")
                .unwrap()
                .options
                .iter()
                .find(|o| o.selected)
                .unwrap()
                .value
                .clone()
        };
        assert_eq!(pick(Lang::Vi), "vi");
        assert_eq!(pick(Lang::En), "en");
    }

    /// Spec account-identity, scenario "Mật khẩu đã bị lộ".
    #[test]
    fn breached_password_message_matches_spec() {
        let flow = registration_flow_with(
            json!([{"id": 4000034, "type": "error", "text": "The password has been found in data breaches and must no longer be used."}]),
        );
        let v = flow_view(Lang::Vi, FlowKind::Registration, &flow);
        let pw = v.forms[0]
            .fields
            .iter()
            .find(|f| f.name == "password")
            .unwrap();
        assert_eq!(pw.messages[0].kind, "error");
        assert!(pw.messages[0]
            .text
            .starts_with("Mật khẩu này đã xuất hiện trong các vụ rò rỉ dữ liệu"));
    }

    #[test]
    fn unknown_messages_keep_original_text() {
        assert_eq!(
            translate(Lang::Vi, 9999999, "Something new"),
            "Something new"
        );
    }

    #[test]
    fn flow_ids_are_url_encoded_in_action() {
        let flow = json!({"id": "a b&c", "ui": {"nodes": [
            {"type": "input", "group": "password", "attributes": {"name": "method", "type": "submit", "value": "password"}}
        ]}});
        assert_eq!(
            flow_view(Lang::Vi, FlowKind::Login, &flow).forms[0].action,
            "/login?flow=a+b%26c"
        );
    }

    /// Trang cài đặt: mỗi nhóm một biểu mẫu, token CSRF có trong mọi biểu mẫu,
    /// mã QR, khóa TOTP, nút và script passkey đều được hiển thị.
    #[test]
    fn settings_groups_become_separate_forms() {
        let flow = json!({"id": "s1", "ui": {"nodes": [
            {"type": "input", "group": "default", "attributes": {"name": "csrf_token", "type": "hidden", "value": "tok"}},
            {"type": "input", "group": "profile", "attributes": {"name": "traits.email", "type": "email", "value": "a@b.c"}, "meta": {"label": {"id": 1070002, "text": "Email"}}},
            {"type": "input", "group": "profile", "attributes": {"name": "method", "type": "submit", "value": "profile"}, "meta": {"label": {"id": 1070003, "text": "Save"}}},
            {"type": "input", "group": "password", "attributes": {"name": "password", "type": "password"}, "meta": {"label": {"id": 1070001, "text": "Password"}}},
            {"type": "input", "group": "password", "attributes": {"name": "method", "type": "submit", "value": "password"}, "meta": {"label": {"id": 1070003, "text": "Save"}}},
            {"type": "img", "group": "totp", "attributes": {"id": "totp_qr", "src": "data:image/png;base64,AAAA"}},
            {"type": "text", "group": "totp", "attributes": {"id": "totp_secret_key", "text": {"id": 1050006, "text": "JBSWY3DPEHPK3PXP", "context": {"secret": "JBSWY3DPEHPK3PXP"}}}, "meta": {"label": {"id": 1050017, "text": "This is your authenticator app secret."}}},
            {"type": "input", "group": "totp", "attributes": {"name": "totp_code", "type": "text"}, "meta": {"label": {"id": 1070006, "text": "Verify code"}}},
            {"type": "input", "group": "totp", "attributes": {"name": "method", "type": "submit", "value": "totp"}, "meta": {"label": {"id": 1070003, "text": "Save"}}},
            {"type": "input", "group": "webauthn", "attributes": {"name": "webauthn_register_trigger", "type": "button", "value": "", "onclick": "window.__oryWebAuthnRegistration({})"}, "meta": {"label": {"id": 1050012, "text": "Add security key"}}},
            {"type": "script", "group": "webauthn", "attributes": {"src": "http://127.0.0.1:4433/.well-known/ory/webauthn.js", "id": "webauthn_script", "async": true, "integrity": "sha512-x", "crossorigin": "anonymous", "referrerpolicy": "no-referrer"}}
        ]}});
        let v = flow_view(Lang::Vi, FlowKind::Settings, &flow);
        let groups: Vec<&str> = v.forms.iter().map(|f| f.group.as_str()).collect();
        assert_eq!(groups, ["password", "profile", "totp", "webauthn"]);
        assert!(v
            .forms
            .iter()
            .all(|f| f.hidden.iter().any(|(k, _)| k == "csrf_token")));
        let totp = &v.forms[2];
        assert_eq!(totp.images, ["data:image/png;base64,AAAA"]);
        assert_eq!(totp.texts[0].id, "totp_secret_key");
        assert_eq!(
            totp.texts[0].lines,
            ["JBSWY3DPEHPK3PXP"],
            "khóa bí mật là dữ liệu, không được dịch"
        );
        assert_eq!(
            totp.texts[0].label,
            "Khóa bí mật (nếu không quét được mã QR)"
        );
        let pk = &v.forms[3].buttons[0];
        assert_eq!(pk.button_type, "button");
        assert!(pk.onclick.contains("oryWebAuthnRegistration"));
        assert_eq!(v.scripts.len(), 1);
        assert!(v.scripts[0].is_async);
    }

    #[test]
    fn lookup_secret_codes_are_listed() {
        let flow = json!({"id": "s1", "ui": {"nodes": [
            {"type": "text", "group": "lookup_secret", "attributes": {"id": "lookup_secret_codes", "text": {"id": 1050015, "text": "a, b", "context": {"secrets": [{"text": "abcd1234"}, {"text": "efgh5678"}]}}}}
        ]}});
        let v = flow_view(Lang::Vi, FlowKind::Settings, &flow);
        assert_eq!(v.forms[0].texts[0].lines, ["abcd1234", "efgh5678"]);
    }
}
