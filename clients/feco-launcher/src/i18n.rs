//! Ngôn ngữ giao diện của launcher: tiếng Việt, tiếng Anh, tiếng Pháp (spec launcher của thay
//! đổi launcher-personalization; design P1) và tiếng Nhật (thay đổi web-ui-and-japanese).
//!
//! Khóa là chuỗi tiếng Việt gốc: `t("Thư viện")` trả bản dịch theo ngôn ngữ đang chọn, chuỗi
//! chưa có trong bảng thì giữ tiếng Việt. Chuỗi có tham số dùng `tf("Đã cài {} {}", &[&a, &b])`;
//! bản dịch giữ đúng số `{}`. Test trong mô-đun này kiểm mọi chuỗi trong mã giao diện đều có bản
//! tiếng Anh, tiếng Pháp và tiếng Nhật (`i18n_ja.rs`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use crate::i18n_ja::JA;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    Vi,
    En,
    Fr,
    Ja,
}

impl Language {
    pub const ALL: [Language; 4] = [Language::Vi, Language::En, Language::Fr, Language::Ja];

    /// Tên ngôn ngữ viết bằng chính ngôn ngữ đó.
    pub const fn native_name(self) -> &'static str {
        match self {
            Language::Vi => "Tiếng Việt",
            Language::En => "English",
            Language::Fr => "Français",
            Language::Ja => "日本語",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_language(lang: Language) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Language::En,
        2 => Language::Fr,
        3 => Language::Ja,
        _ => Language::Vi,
    }
}

fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static MAP: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    MAP.get_or_init(|| TABLE.iter().map(|(vi, en, fr)| (*vi, (*en, *fr))).collect())
}

/// Bản dịch của `vi` theo ngôn ngữ đang chọn.
pub fn t(vi: &'static str) -> &'static str {
    translate(language(), vi)
}

fn ja_table() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| JA.iter().copied().collect())
}

pub fn translate(lang: Language, vi: &'static str) -> &'static str {
    if lang == Language::Ja {
        return ja_table().get(vi).copied().unwrap_or(vi);
    }
    match (lang, table().get(vi)) {
        (Language::En, Some((en, _))) => en,
        (Language::Fr, Some((_, fr))) => fr,
        _ => vi,
    }
}

/// Như [`t`], rồi điền lần lượt `args` vào các chỗ `{}`.
pub fn tf(vi: &'static str, args: &[&dyn Display]) -> String {
    fill(t(vi), args)
}

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    let mut args = args.iter();
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        if let Some(a) = args.next() {
            out.push_str(&a.to_string());
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

/// (tiếng Việt, tiếng Anh, tiếng Pháp).
const TABLE: &[(&str, &str, &str)] = &[
    // Thanh bên, trang
    ("Thư viện", "Library", "Bibliothèque"),
    ("Cửa hàng", "Store", "Boutique"),
    ("Thông báo", "Notifications", "Notifications"),
    ("Cài đặt", "Settings", "Paramètres"),
    ("Thư viện  ({} cập nhật)", "Library  ({} updates)", "Bibliothèque  ({} mises à jour)"),
    ("Thông báo  ({})", "Notifications  ({})", "Notifications  ({})"),
    ("Đã kết nối", "Connected", "Connecté"),
    ("Đang ngoại tuyến", "Offline", "Hors ligne"),
    ("Không tìm thấy app trong Cửa hàng", "App not found in the Store", "Appli introuvable dans la Boutique"),
    ("Đồng bộ", "Sync", "Synchroniser"),
    ("Đồng bộ lúc {}", "Synced at {}", "Synchronisé à {}"),
    ("Đăng nhập", "Sign in", "Se connecter"),
    ("Đăng xuất", "Sign out", "Se déconnecter"),
    ("Đã đăng nhập", "Signed in", "Connecté"),
    ("Bạn có thể đóng tab này và quay lại VietLauncher.", "You can close this tab and return to VietLauncher.", "Vous pouvez fermer cet onglet et revenir à VietLauncher."),
    ("Liên kết đăng nhập không hợp lệ", "Invalid sign-in link", "Lien de connexion non valide"),
    ("Hãy quay lại VietLauncher và bấm Đăng nhập lần nữa.", "Go back to VietLauncher and click Sign in again.", "Revenez à VietLauncher et cliquez à nouveau sur Se connecter."),
    ("Đóng tab này bằng", "Close this tab with", "Fermez cet onglet avec"),
    ("Đăng nhập an toàn qua tài khoản V-Eco", "Signed in securely with your V-Eco account", "Connexion sécurisée avec votre compte V-Eco"),
    ("Liên kết này đã được dùng hoặc thuộc về một lần đăng nhập cũ.", "This link was already used or belongs to an older sign-in.", "Ce lien a déjà été utilisé ou appartient à une connexion précédente."),
    ("Chưa đăng nhập", "Not signed in", "Non connecté"),
    ("Chưa đăng nhập.", "Not signed in.", "Non connecté."),
    // Thanh công cụ
    ("{} app", "{} apps", "{} applis"),
    ("Tìm theo tên, mô tả, nhà phát triển...", "Search by name, description, developer...", "Rechercher par nom, description, développeur..."),
    ("Mọi nhóm", "All categories", "Toutes les catégories"),
    ("Nhóm: {}", "Category: {}", "Catégorie : {}"),
    ("Sắp xếp: {}", "Sort: {}", "Tri : {}"),
    ("Xóa bộ lọc", "Clear filters", "Effacer les filtres"),
    ("Cập nhật tất cả ({})", "Update all ({})", "Tout mettre à jour ({})"),
    ("Chào mừng trở lại, {}", "Welcome back, {}", "Bon retour, {}"),
    ("Chào mừng đến với V-Eco", "Welcome to V-Eco", "Bienvenue sur V-Eco"),
    ("Không gian của bạn", "Your workspace", "Votre espace"),
    (
        "Tập trung các ứng dụng đã cài đặt và bản cập nhật mới nhất.",
        "Your installed apps and latest updates, all in one place.",
        "Vos applications installées et leurs dernières mises à jour, au même endroit.",
    ),
    ("Đã cài đặt", "Installed", "Installées"),
    ("Bản cập nhật", "Updates", "Mises à jour"),
    (
        "Khám phá những ứng dụng đáng tin cậy cho công việc và cuộc sống.",
        "Discover trusted apps for work and everyday life.",
        "Découvrez des applications fiables pour le travail et le quotidien.",
    ),
    (
        "Quản lý ứng dụng đã cài đặt, bản cập nhật và quyền truy cập.",
        "Manage your installed apps, updates, and access.",
        "Gérez vos applications installées, leurs mises à jour et leurs autorisations.",
    ),
    ("Không có app nào khớp", "No matching apps", "Aucune appli ne correspond"),
    ("Chưa cài app nào.", "No apps installed yet.", "Aucune appli installée."),
    ("Mở Cửa hàng", "Open the Store", "Ouvrir la Boutique"),
    ("Danh mục trống.", "The catalog is empty.", "Le catalogue est vide."),
    ("Đang ngoại tuyến. Danh mục sẽ cập nhật khi có mạng; các app đã cài vẫn mở được.", "Offline. The catalog will update when you're back online; installed apps still open.", "Hors ligne. Le catalogue sera mis à jour au retour du réseau ; les applis installées s'ouvrent toujours."),
    ("Xem chi tiết", "View details", "Voir les détails"),
    ("Sắp ra mắt", "Coming soon", "Bientôt disponible"),
    ("Chưa có bản {}", "Not on {} yet", "Pas encore sur {}"),
    ("Chưa có bản cho máy này", "Not available for this computer yet", "Pas encore disponible pour cet ordinateur"),
    ("Chưa có app nào cho {}. Các app dưới đây đã có cho máy khác.", "No apps for {} yet. The apps below are available for other computers.", "Aucune appli pour {} pour l'instant. Les applis ci-dessous existent pour d'autres ordinateurs."),
    ("Xem chi tiết ↗", "View details ↗", "Voir les détails ↗"),
    // Thẻ app
    ("Mở", "Open", "Ouvrir"),
    ("Mở (terminal)", "Open (terminal)", "Ouvrir (terminal)"),
    ("Cài", "Install", "Installer"),
    ("Cập nhật", "Update", "Mettre à jour"),
    ("Đã cài", "Installed", "Installée"),
    ("Đã bị thu hồi", "Revoked", "Révoquée"),
    ("Có bản {}", "Version {} available", "Version {} disponible"),
    ("Bản {}", "Version {}", "Version {}"),
    ("có bản cập nhật", "update available", "mise à jour disponible"),
    ("· chạy trong terminal", "· runs in a terminal", "· s'exécute dans un terminal"),
    ("Cập nhật lên {}", "Update to {}", "Mettre à jour vers {}"),
    ("Quay lại {}", "Roll back to {}", "Revenir à {}"),
    ("Xem mã nguồn", "View source code", "Voir le code source"),
    ("Gỡ...", "Uninstall...", "Désinstaller..."),
    ("Mã nguồn", "Source code", "Code source"),
    ("Mã nguồn (GitHub)", "Source code (GitHub)", "Code source (GitHub)"),
    ("Website", "Website", "Site web"),
    (
        "Phiên bản này đã bị thu hồi: {}. Hãy cập nhật, quay lại bản trước hoặc gỡ app.",
        "This version was revoked: {}. Update, roll back or uninstall the app.",
        "Cette version a été révoquée : {}. Mettez à jour, revenez à la version précédente ou désinstallez l'appli.",
    ),
    // Hộp thoại
    ("Cài {} {}?", "Install {} {}?", "Installer {} {} ?"),
    (
        "Dung lượng tải về: {} MB. Gói được kiểm tra chữ ký của V-Eco trước khi cài.",
        "Download size: {} MB. The package's V-Eco signature is checked before installing.",
        "Taille du téléchargement : {} Mo. La signature V-Eco du paquet est vérifiée avant l'installation.",
    ),
    ("App này chạy với quyền như mọi ứng dụng khác trên máy bạn", "This app runs with the same permissions as any other app on your computer", "Cette appli s'exécute avec les mêmes droits que toute autre application de votre ordinateur"),
    ("Hủy", "Cancel", "Annuler"),
    ("Gỡ {}?", "Uninstall {}?", "Désinstaller {} ?"),
    ("Gỡ", "Uninstall", "Désinstaller"),
    ("Xóa cả dữ liệu cục bộ của app trên máy này", "Also delete the app's local data on this computer", "Supprimer aussi les données locales de l'appli sur cet ordinateur"),
    ("Gỡ app không thu hồi quyền dữ liệu bạn đã cấp cho app.", "Uninstalling doesn't revoke the data access you granted the app.", "La désinstallation ne révoque pas l'accès aux données accordé à l'appli."),
    ("Quản lý quyền ở trang Ứng dụng đã kết nối", "Manage access on the Connected apps page", "Gérer les accès sur la page Applis connectées"),
    // Trạng thái và thông báo
    ("Đang đăng nhập lại và đồng bộ...", "Signing in again and syncing...", "Reconnexion et synchronisation..."),
    ("Đang chờ đăng nhập trong trình duyệt...", "Waiting for sign-in in your browser...", "En attente de la connexion dans le navigateur..."),
    ("Xin chào {}", "Hello {}", "Bonjour {}"),
    ("Đang đăng xuất...", "Signing out...", "Déconnexion..."),
    ("Đã đăng xuất", "Signed out", "Déconnecté"),
    ("Đang đồng bộ...", "Syncing...", "Synchronisation..."),
    ("Đang cài {} {}...", "Installing {} {}...", "Installation de {} {}..."),
    ("Đã cài {} {}", "Installed {} {}", "{} {} installée"),
    ("Đang cập nhật...", "Updating...", "Mise à jour..."),
    ("không có bản cập nhật", "no update available", "aucune mise à jour disponible"),
    ("Đã cập nhật {} lên {}", "Updated {} to {}", "{} mise à jour vers {}"),
    ("{} đã được đưa về {} theo V-Eco", "V-Eco moved {} back to {}", "V-Eco a ramené {} à la version {}"),
    ("Đang cập nhật tất cả...", "Updating everything...", "Mise à jour de tout..."),
    ("Đang quay lại bản trước...", "Rolling back...", "Retour à la version précédente..."),
    ("Đã quay lại {} {}", "Rolled back to {} {}", "Retour à {} {}"),
    ("Đang gỡ...", "Uninstalling...", "Désinstallation..."),
    (
        "Đã gỡ {}. Quyền dữ liệu bạn đã cấp cho app vẫn còn; thu hồi ở trang \"Ứng dụng đã kết nối\".",
        "Uninstalled {}. The data access you granted the app remains; revoke it on the \"Connected apps\" page.",
        "{} désinstallée. L'accès aux données accordé à l'appli reste actif ; révoquez-le sur la page « Applis connectées ».",
    ),
    ("Không mở được trình duyệt: {}", "Couldn't open the browser: {}", "Impossible d'ouvrir le navigateur : {}"),
    ("Đang mở...", "Opening...", "Ouverture..."),
    ("Đã mở {} {}{}", "Opened {} {}{}", "{} {} ouverte{}"),
    (" (không lấy được mã đăng nhập: {})", " (couldn't get a sign-in code: {})", " (impossible d'obtenir un code de connexion : {})"),
    (" (chưa đăng nhập: app sẽ tự yêu cầu đăng nhập)", " (not signed in: the app will ask you to sign in)", " (non connecté : l'appli vous demandera de vous connecter)"),
    ("không mở được {}: {}", "couldn't open {}: {}", "impossible d'ouvrir {} : {}"),
    ("không tìm thấy phông chữ hệ thống; đặt FECO_LAUNCHER_FONT=<đường dẫn .ttf>", "no system font found; set FECO_LAUNCHER_FONT=<path to a .ttf>", "aucune police système trouvée ; définissez FECO_LAUNCHER_FONT=<chemin d'un .ttf>"),
    ("không đọc được root.json tin cậy {}: {}", "couldn't read the trusted root.json {}: {}", "impossible de lire le root.json de confiance {} : {}"),
    ("không mở được API cục bộ: {}", "couldn't start the local API: {}", "impossible de démarrer l'API locale : {}"),
    ("Mọi app đã ở bản mới nhất", "All apps are up to date", "Toutes les applis sont à jour"),
    ("Đã cập nhật {} app", "Updated {} apps", "{} applis mises à jour"),
    ("Cập nhật lỗi (bản cũ vẫn dùng được): {}", "Update failed (the previous version still works): {}", "Échec de la mise à jour (l'ancienne version fonctionne toujours) : {}"),
    ("Không lưu được cài đặt: {}", "Couldn't save settings: {}", "Impossible d'enregistrer les paramètres : {}"),
    ("Chưa có thông báo nào. Đăng nhập để nhận thông báo về đơn hàng, thanh toán, cập nhật app.", "No notifications yet. Sign in to get notifications about orders, payments and app updates.", "Aucune notification. Connectez-vous pour être averti des commandes, paiements et mises à jour."),
    // Cài đặt
    ("Cài đặt giao diện lưu trên máy này, không gửi lên máy chủ.", "Appearance settings are stored on this computer and never sent to the server.", "Les paramètres d'apparence sont enregistrés sur cet ordinateur et jamais envoyés au serveur."),
    ("Giao diện", "Appearance", "Apparence"),
    ("Ngôn ngữ", "Language", "Langue"),
    ("Phong cách", "Style", "Style"),
    ("Phong cách này dùng bảng màu riêng; chủ đề và màu nhấn không áp dụng.", "This style has its own palette; theme and accent color don't apply.", "Ce style a sa propre palette ; le thème et la couleur d'accent ne s'appliquent pas."),
    ("Chủ đề", "Theme", "Thème"),
    ("Màu nhấn", "Accent color", "Couleur d'accent"),
    ("Cỡ chữ", "Text size", "Taille du texte"),
    ("Bố cục mặc định", "Default layout", "Disposition par défaut"),
    ("Cỡ ô lưới", "Tile size", "Taille des tuiles"),
    ("Trang mở đầu", "Start page", "Page d'accueil"),
    ("Hiển thị", "Display", "Affichage"),
    ("Hiện mô tả ngắn của app", "Show short app descriptions", "Afficher les descriptions courtes"),
    ("Chế độ gọn (ít khoảng trống)", "Compact mode (less spacing)", "Mode compact (moins d'espace)"),
    ("Khôi phục mặc định", "Restore defaults", "Rétablir les valeurs par défaut"),
    ("Tự động cập nhật app (kiểm tra khi mở và mỗi 6 giờ)", "Update apps automatically (checks at startup and every 6 hours)", "Mettre à jour les applis automatiquement (au démarrage et toutes les 6 heures)"),
    ("Kiểm tra cập nhật ngay", "Check for updates now", "Rechercher des mises à jour"),
    ("AI cho app", "AI for apps", "IA des applis"),
    ("Đám mây (mặc định): máy chủ V-Eco trả lời, dùng được trên mọi thiết bị", "Cloud (default): V-Eco's servers answer, on every device", "Cloud (par défaut) : les serveurs V-Eco répondent, sur tous les appareils"),
    ("Trên máy này: câu hỏi không rời khỏi máy (cần gói Local AI)", "On this computer: questions never leave it (needs the Local AI package)", "Sur cet ordinateur : les questions n'en sortent pas (paquet Local AI requis)"),
    ("Lựa chọn lưu vào tài khoản: mọi app con, web và app di động dùng cùng lựa chọn.", "The choice is saved to your account: every app, the website and the mobile app follow it.", "Le choix est enregistré dans votre compte : toutes les applis, le site et l'appli mobile le suivent."),
    ("Chưa đăng nhập: chỉ AI trên máy này dùng được. Đăng nhập để dùng AI đám mây.", "Not signed in: only AI on this computer works. Sign in to use cloud AI.", "Non connecté : seule l'IA sur cet ordinateur fonctionne. Connectez-vous pour utiliser l'IA cloud."),
    ("App dùng AI đám mây của V-Eco.", "Apps use V-Eco's cloud AI.", "Les applis utilisent l'IA cloud de V-Eco."),
    ("Chưa cài gói AI tại chỗ: cài \"Local AI\" trong Cửa hàng. Trong lúc đó app báo AI chưa sẵn sàng (không gửi lên đám mây).", "The local AI package is not installed: install \"Local AI\" from the Store. Until then apps report that AI is not ready (nothing goes to the cloud).", "Le paquet d'IA locale n'est pas installé : installez « Local AI » depuis la Boutique. En attendant, les applis indiquent que l'IA n'est pas prête (rien n'est envoyé au cloud)."),
    ("Máy này chưa đủ mạnh cho mô hình nào: hãy chọn Đám mây.", "This computer is not powerful enough for any model: choose Cloud.", "Cet ordinateur n'est assez puissant pour aucun modèle : choisissez Cloud."),
    ("Đang lưu lựa chọn AI...", "Saving the AI choice...", "Enregistrement du choix d'IA..."),
    ("Chưa lưu được lựa chọn AI vào tài khoản: {}", "Could not save the AI choice to your account: {}", "Impossible d'enregistrer le choix d'IA dans votre compte : {}"),
    ("Đã chọn chạy AI trên máy này cho mọi app.", "AI now runs on this computer for every app.", "L'IA s'exécute maintenant sur cet ordinateur pour toutes les applis."),
    ("Đã chọn AI đám mây của V-Eco cho mọi app.", "Every app now uses V-Eco's cloud AI.", "Toutes les applis utilisent maintenant l'IA cloud de V-Eco."),
    ("Sẵn sàng: {} (chạy khi app cần, tắt sau 10 phút rảnh)", "Ready: {} (starts when an app needs it, stops after 10 idle minutes)", "Prête : {} (démarre quand une appli en a besoin, s'arrête après 10 minutes d'inactivité)"),
    ("Đang khởi động {}…", "Starting {}…", "Démarrage de {}…"),
    ("Đang chạy: {}", "Running: {}", "En cours : {}"),
    ("Lỗi: {}", "Error: {}", "Erreur : {}"),
    ("Máy này: RAM {} GB, GPU {} GB", "This computer: {} GB RAM, {} GB GPU", "Cet ordinateur : {} Go de RAM, {} Go de GPU"),
    ("{}: {} lượt", "{}: {} requests", "{} : {} requêtes"),
    ("Mô hình", "Model", "Modèle"),
    ("Tự động theo phần cứng", "Automatic (by hardware)", "Automatique (selon le matériel)"),
    ("{} ({}, cần RAM {} GB)", "{} ({}, needs {} GB RAM)", "{} ({}, {} Go de RAM requis)"),
    ("{} ({}, cần GPU {} GB)", "{} ({}, needs a {} GB GPU)", "{} ({}, GPU de {} Go requis)"),
    ("Máy này không đủ RAM hoặc GPU cho mô hình này", "This computer does not have enough RAM or GPU memory for this model", "Cet ordinateur n'a pas assez de RAM ou de mémoire GPU pour ce modèle"),
    ("Thêm mô hình trong Cửa hàng (gói \"Mô hình cho Local AI\"); đổi mô hình có hiệu lực từ câu hỏi tiếp theo.", "Add models from the Store (\"Model for Local AI\" packages); a new model is used from the next question.", "Ajoutez des modèles depuis la Boutique (paquets « Modèle pour Local AI ») ; un nouveau modèle sert dès la question suivante."),
    ("AI tại chỗ chạy tự động khi app cần; chọn mô hình và xem trạng thái trong Cài đặt.", "Local AI starts automatically when an app needs it; choose the model and see its status in Settings.", "Local AI démarre automatiquement quand une appli en a besoin ; choisissez le modèle et voyez son état dans Paramètres."),
    ("Tài khoản", "Account", "Compte"),
    ("Đã đăng nhập: {}", "Signed in as {}", "Connecté en tant que {}"),
    ("Ứng dụng đã kết nối", "Connected apps", "Applis connectées"),
    // Vai trò nền tảng (platform-roles)
    ("Quản trị viên", "Administrator", "Administrateur"),
    ("Lập trình viên", "Developer", "Développeur"),
    ("Người sử dụng ứng dụng", "App user", "Utilisateur"),
    ("Cổng nhà phát triển", "Developer portal", "Portail développeur"),
    ("Dữ liệu phân phối của máy chủ đã hết hạn nên danh mục chưa cập nhật được. Các app đã cài vẫn mở được; VietLauncher sẽ tự thử lại. Nếu giờ trên máy tính đang sai, hãy chỉnh lại giờ.", "The server's distribution data has expired, so the catalog could not be updated. Installed apps still open; VietLauncher will try again. If your computer's clock is wrong, please correct it.", "Les données de distribution du serveur ont expiré : le catalogue n'a pas pu être mis à jour. Les applis installées s'ouvrent toujours ; VietLauncher réessaiera. Si l'horloge de l'ordinateur est fausse, corrigez-la."),
    ("Dữ liệu phân phối từ máy chủ không hợp lệ nên đã bị từ chối. Danh mục chưa cập nhật được; các app đã cài vẫn mở được.", "The distribution data from the server is invalid and was rejected. The catalog could not be updated; installed apps still open.", "Les données de distribution du serveur ne sont pas valides et ont été refusées. Le catalogue n'a pas pu être mis à jour ; les applis installées s'ouvrent toujours."),
    ("VietLauncher {} đã tải xong. Khởi động lại để cập nhật.", "VietLauncher {} is ready. Restart to update.", "VietLauncher {} est prêt. Redémarrez pour mettre à jour."),
    ("Không khởi động lại được: {}", "Could not restart: {}", "Impossible de redémarrer : {}"),
    ("VietLauncher không khởi động được", "VietLauncher could not start", "VietLauncher n'a pas pu démarrer"),
    ("Bản VietLauncher này thiếu cấu hình. Hãy tải bản mới, hoặc báo cho quản trị viên.", "This copy of VietLauncher is missing its configuration. Download a new copy, or tell your administrator.", "Cette copie de VietLauncher n'a pas sa configuration. Téléchargez une nouvelle copie ou prévenez votre administrateur."),
    ("Bảng quản trị", "Admin console", "Console d'administration"),
    ("Trang chủ quản trị", "Admin home", "Accueil de l'administration"),
    ("Hàng chờ duyệt app", "App review queue", "File de vérification des applis"),
    ("Hỗ trợ người dùng", "User support", "Support utilisateurs"),
    ("Hoàn tiền", "Refunds", "Remboursements"),
    ("Phân quyền", "Roles and permissions", "Rôles et autorisations"),
    ("Báo cáo tin nhắn", "Chat reports", "Signalements de chat"),
    ("Vai trò: {}", "Role: {}", "Rôle : {}"),
    ("Giới thiệu", "About", "À propos"),
    ("Phiên bản", "Version", "Version"),
    ("Nền tảng", "Platform", "Plateforme"),
    ("Thư mục dữ liệu", "Data folder", "Dossier de données"),
    ("{}. Mọi gói cài đặt được kiểm tra chữ ký của V-Eco trước khi cài.", "{}. Every package's V-Eco signature is checked before installing.", "{}. La signature V-Eco de chaque paquet est vérifiée avant l'installation."),
    // Trang chi tiết
    ("App này không còn trong danh mục.", "This app is no longer in the catalog.", "Cette appli n'est plus dans le catalogue."),
    ("Phím mũi tên phải", "Right arrow key", "Flèche droite"),
    ("Phím mũi tên trái", "Left arrow key", "Flèche gauche"),
    ("‹ Thư viện", "‹ Library", "‹ Bibliothèque"),
    ("‹ Cửa hàng", "‹ Store", "‹ Boutique"),
    ("Sau ›", "Next ›", "Suivante ›"),
    ("Sau: {} ›", "Next: {} ›", "Suivante : {} ›"),
    ("‹ Trước", "‹ Previous", "‹ Précédente"),
    ("‹ Trước: {}", "‹ Previous: {}", "‹ Précédente : {}"),
    ("Phiên bản đã cài bị thu hồi: {}", "The installed version was revoked: {}", "La version installée a été révoquée : {}"),
    ("Tính năng", "Features", "Fonctionnalités"),
    ("Có gì mới trong bản {}", "What's new in {}", "Nouveautés de la version {}"),
    ("Phát hành ngày {}", "Released on {}", "Publiée le {}"),
    ("Thông tin", "Information", "Informations"),
    ("Mở Cài đặt trong cửa sổ riêng", "Open Settings in a separate window", "Ouvrir les Paramètres dans une fenêtre séparée"),
    ("Thêm thao tác", "More actions", "Plus d'actions"),
    ("Phiên bản mới nhất", "Latest version", "Dernière version"),
    ("Chưa cài", "Not installed", "Non installée"),
    ("Ngày phát hành", "Release date", "Date de publication"),
    ("Dung lượng tải về", "Download size", "Taille du téléchargement"),
    ("Chạy trên", "Runs on", "Fonctionne sur"),
    ("Nhà phát triển", "Developer", "Développeur"),
    ("Nhóm", "Category", "Catégorie"),
    ("Giấy phép", "License", "Licence"),
    ("Cách chạy", "How it runs", "Exécution"),
    ("Trong cửa sổ terminal", "In a terminal window", "Dans une fenêtre de terminal"),
    ("Cửa sổ riêng của app", "In its own window", "Dans sa propre fenêtre"),
    ("Tài khoản V-Eco", "V-Eco account", "Compte V-Eco"),
    ("Đăng nhập một lần qua VietLauncher", "Single sign-on through VietLauncher", "Authentification unique via VietLauncher"),
    ("Không dùng", "Not used", "Non utilisé"),
    ("{}. Gói được kiểm tra chữ ký của V-Eco trước khi cài.", "{}. The package's V-Eco signature is checked before installing.", "{}. La signature V-Eco du paquet est vérifiée avant l'installation."),
    // Sắp xếp (library.rs)
    ("Tên (A–Z)", "Name (A–Z)", "Nom (A–Z)"),
    ("Mở gần đây", "Recently opened", "Ouvertes récemment"),
    ("Cài gần đây", "Recently installed", "Installées récemment"),
    ("Dung lượng", "Size", "Taille"),
    // Nhóm app (library.rs)
    ("Năng suất", "Productivity", "Productivité"),
    ("Công cụ", "Tools", "Outils"),
    ("Hệ thống", "System", "Système"),
    ("Lập trình", "Development", "Développement"),
    ("Giáo dục", "Education", "Éducation"),
    ("Trò chơi", "Games", "Jeux"),
    ("Đồ họa", "Graphics", "Graphisme"),
    ("Âm nhạc", "Music", "Musique"),
    ("Video", "Video", "Vidéo"),
    ("Kinh doanh", "Business", "Affaires"),
    ("Khác", "Other", "Autre"),
    // Cài đặt (prefs.rs)
    ("Theo hệ thống", "System", "Système"),
    ("Sáng", "Light", "Clair"),
    ("Tối", "Dark", "Sombre"),
    ("Xanh dương", "Blue", "Bleu"),
    ("Xanh ngọc", "Teal", "Sarcelle"),
    ("Xanh lá", "Green", "Vert"),
    ("Tím", "Purple", "Violet"),
    ("Hồng", "Pink", "Rose"),
    ("Cam", "Orange", "Orange"),
    ("Lưới", "Grid", "Grille"),
    ("Danh sách", "List", "Liste"),
    ("Nhỏ", "Small", "Petite"),
    ("Vừa", "Medium", "Moyenne"),
    ("Lớn", "Large", "Grande"),
    // Phong cách (style.rs)
    ("Chân phương", "Plain", "Sobre"),
    ("Trang nhã", "Elegant", "Élégant"),
    ("Phẳng, góc gần vuông; theo chủ đề và màu nhấn bạn chọn", "Flat with near-square corners; follows your theme and accent color", "Plat, coins presque carrés ; suit votre thème et votre couleur d'accent"),
    ("Nút và thẻ bo tròn, thoáng hơn; theo chủ đề và màu nhấn bạn chọn", "Rounded buttons and cards, more breathing room; follows your theme and accent color", "Boutons et cartes arrondis, plus aéré ; suit votre thème et votre couleur d'accent"),
    ("Cảm hứng từ bảng màu bản phác thảo: giấy da, nâu sepia, đất nung", "Inspired by a sketchbook palette: parchment, sepia, terracotta", "Inspiré d'une palette de croquis : parchemin, sépia, terre cuite"),
    ("Cảm hứng từ bảng màu bích họa: vữa sáng, xanh lam đá, đỏ đất", "Inspired by a fresco palette: pale plaster, stone blue, earth red", "Inspiré d'une palette de fresque : enduit clair, bleu de pierre, rouge de terre"),
    ("Cảm hứng từ bảng màu trời đêm: xanh thẫm, vàng crôm, xanh coban", "Inspired by a night-sky palette: deep blue, chrome yellow, cobalt", "Inspiré d'une palette de ciel nocturne : bleu profond, jaune de chrome, cobalt"),
    ("Cảm hứng từ bảng màu mặt nước: lục nhạt, tím oải hương, hồng phấn", "Inspired by a water-garden palette: pale green, lavender, powder pink", "Inspiré d'une palette de jardin d'eau : vert pâle, lavande, rose poudré"),
    ("Cảm hứng từ tranh lập thể: xanh lam, góc vuông, viền đậm", "Inspired by cubism: blues, square corners, bold outlines", "Inspiré du cubisme : bleus, coins carrés, contours marqués"),
    ("Giấy da", "Parchment", "Parchemin"),
    ("Bích họa", "Fresco", "Fresque"),
    ("Trời sao", "Starry night", "Nuit étoilée"),
    ("Hồ sen", "Lotus pond", "Étang aux lotus"),
    ("Lập thể", "Cubist", "Cubiste"),
    ("Hoa huệ", "Lily", "Lys"),
    ("Phố cổ", "Old quarter", "Vieux quartier"),
    ("Sơn mài", "Lacquer", "Laque"),
    ("Cảm hứng từ bảng màu sơn dầu: trắng ngà, lục nhạt, vàng hoa huệ", "Inspired by an oil-painting palette: ivory, pale green, lily yellow", "Inspiré d'une palette de peinture à l'huile : ivoire, vert pâle, jaune de lys"),
    ("Cảm hứng từ bảng màu phố cũ: vàng đất, xám ngói, nâu son", "Inspired by an old-quarter palette: ochre, roof-tile grey, rust brown", "Inspiré d'une palette de vieux quartier : ocre, gris tuile, brun rouille"),
    ("Cảm hứng từ bảng màu sơn mài: đen then, son đỏ, vàng thếp", "Inspired by a lacquer palette: lacquer black, cinnabar red, gold leaf", "Inspiré d'une palette de laque : noir de laque, rouge cinabre, feuille d'or"),
    ("Không đủ V-Coin. Hãy nạp thêm trong Ví V-Coin.", "Not enough V-Coin. Top up in your V-Coin wallet.", "V-Coin insuffisants. Rechargez votre portefeuille V-Coin."),
    ("Giá app vừa thay đổi. Hãy đồng bộ rồi thử lại.", "The app price just changed. Sync, then try again.", "Le prix de l'application vient de changer. Synchronisez puis réessayez."),
    ("Ví V-Coin của bạn đang bị khóa.", "Your V-Coin wallet is frozen.", "Votre portefeuille V-Coin est gelé."),
    ("Giá", "Price", "Prix"),
    ("Số dư hiện tại", "Current balance", "Solde actuel"),
    ("Số dư sau khi mua", "Balance after purchase", "Solde après l'achat"),
    ("Nạp V-Coin", "Top up V-Coin", "Recharger des V-Coin"),
    ("Mua xong, app được cài ngay. Quyền sử dụng gắn với tài khoản của bạn.", "The app installs right after purchase. The licence is tied to your account.", "L'application s'installe juste après l'achat. La licence est liée à votre compte."),
    ("Mua", "Buy", "Acheter"),
    ("Lập trình viên cá nhân", "Individual developer", "Développeur individuel"),
    ("Công ty phát triển phần mềm", "Software company", "Société de développement"),
    ("Khách hàng cá nhân", "Individual customer", "Client particulier"),
    ("Khách hàng doanh nghiệp", "Business customer", "Client entreprise"),
    ("Người dùng phổ thông", "General user", "Utilisateur standard"),
    ("Ví V-Coin đang bị khóa", "V-Coin wallet is frozen", "Portefeuille V-Coin gelé"),
    ("Số dư V-Coin · bấm để nạp hoặc rút", "V-Coin balance · click to top up or withdraw", "Solde V-Coin · cliquez pour recharger ou retirer"),
    ("Đăng nhập để mua", "Sign in to buy", "Se connecter pour acheter"),
    ("Cài lại", "Reinstall", "Réinstaller"),
    ("Đăng nhập để cài", "Sign in to install", "Se connecter pour installer"),
    ("Hãy đăng nhập để cài app.", "Sign in to install apps.", "Connectez-vous pour installer des apps."),
    ("Không đọc được mã máy này nên không cài được app.", "Couldn't read this computer's ID, so the app can't be installed.", "Impossible de lire l'identifiant de cet ordinateur : l'app ne peut pas être installée."),
    ("App này có giá. Hãy mua trong V-Store trước khi cài.", "This is a paid app. Buy it in V-Store before installing.", "Cette app est payante. Achetez-la dans V-Store avant de l'installer."),
    ("Giấy phép cài máy chủ trả về không hợp lệ.", "The install license from the server is invalid.", "La licence d'installation renvoyée par le serveur n'est pas valide."),
    ("Không đọc được mã máy này nên không mở được app.", "Couldn't read this computer's ID, so the app can't be opened.", "Impossible de lire l'identifiant de cet ordinateur : l'app ne peut pas être ouverte."),
    ("Hãy đăng nhập để kích hoạt bản cài trên máy này.", "Sign in to activate the install on this computer.", "Connectez-vous pour activer l'installation sur cet ordinateur."),
    ("Bản cài này không thuộc máy này. Hãy cài lại app trên máy này.", "This install doesn't belong to this computer. Reinstall the app on this computer.", "Cette installation n'appartient pas à cet ordinateur. Réinstallez l'app sur cet ordinateur."),
    ("Chưa mở bán", "Not on sale yet", "Pas encore en vente"),
    ("Đăng nhập để kích hoạt bản cài trên máy này.", "Sign in to activate this install on this computer.", "Connectez-vous pour activer cette installation sur cet ordinateur."),
    ("Bản cài này không thuộc máy này.", "This install doesn't belong to this computer.", "Cette installation n'appartient pas à cet ordinateur."),
    ("Đang mua {}...", "Buying {}...", "Achat de {}..."),
    ("Mua {}?", "Buy {}?", "Acheter {} ?"),
    ("Còn thiếu {}", "{} short", "Il manque {}"),
    ("Đã mua và cài {} {}. Số dư: {}", "Bought and installed {} {}. Balance: {}", "{} {} acheté et installé. Solde : {}"),
    ("Có bản cập nhật mới", "New updates available", "Nouvelles mises à jour disponibles"),
    ("Bản mới được V-Eco ký và kiểm tra trước khi cài. Dữ liệu của app được giữ nguyên.", "New versions are signed and checked by V-Eco before installing. Your app data is kept.", "Les nouvelles versions sont signées et vérifiées par V-Eco avant l'installation. Les données de l'application sont conservées."),
    ("Bỏ qua bản này", "Skip this version", "Ignorer cette version"),
    ("Để sau", "Later", "Plus tard"),
    ("Đang mở cửa sổ khác. Đóng cửa sổ đó để tiếp tục.", "Another window is open. Close it to continue.", "Une autre fenêtre est ouverte. Fermez-la pour continuer."),
    ("Xem", "View", "Voir"),
    ("Có {} bản cập nhật mới cho app của bạn", "{} new updates for your apps", "{} nouvelles mises à jour pour vos applications"),
    ("V-Eco trên web", "V-Eco on the web", "V-Eco sur le web"),
    ("Hồ sơ và vai trò", "Profile and role", "Profil et rôle"),
    ("Ví V-Coin", "V-Coin wallet", "Portefeuille V-Coin"),
    ("Ứng dụng của tôi", "My apps", "Mes applications"),
    ("Dự án phần mềm", "Software projects", "Projets logiciels"),
    ("Đơn xây app", "Custom app orders", "Commandes d'applications"),
    ("App web", "Web app", "App web"),
    ("Thêm", "Add", "Ajouter"),
    ("Đã thêm", "Added", "Ajoutée"),
    ("Thu gọn thanh bên (Ctrl+B)", "Collapse sidebar (Ctrl+B)", "Réduire la barre latérale (Ctrl+B)"),
    ("Mở rộng thanh bên (Ctrl+B)", "Expand sidebar (Ctrl+B)", "Développer la barre latérale (Ctrl+B)"),
    ("Trình duyệt web", "Web browser", "Navigateur web"),
    ("Thêm {} vào Thư viện?", "Add {} to your Library?", "Ajouter {} à la Bibliothèque ?"),
    ("App web mở bằng trình duyệt tại {} và đăng nhập bằng tài khoản V-Eco.", "This web app opens in your browser at {} and signs in with your V-Eco account.", "Cette app web s’ouvre dans le navigateur à l’adresse {} et se connecte avec votre compte V-Eco."),
    ("Đã mở {} trong trình duyệt", "Opened {} in your browser", "{} ouverte dans le navigateur"),
    ("Tin nhắn", "Messages", "Messages"),
    ("Tin nhắn  ({})", "Messages  ({})", "Messages  ({})"),
    ("Phiên đăng nhập đã hết hạn, hãy đăng nhập lại.", "Your session has expired. Please sign in again.", "Votre session a expiré. Reconnectez-vous."),
    ("Không kết nối được máy chủ. Tin nhắn sẽ được tải lại khi có mạng.", "Cannot reach the server. Messages will reload when you are back online.", "Impossible de joindre le serveur. Les messages seront rechargés une fois la connexion rétablie."),
    ("Đang kiểm tra", "Checking", "Vérification en cours"),
    ("Đã quét, an toàn", "Scanned, safe", "Analysé, sans danger"),
    ("Có mã độc, đã chặn tải", "Malware found, download blocked", "Logiciel malveillant détecté, téléchargement bloqué"),
    ("Chưa kiểm tra được, chưa tải được", "Could not be checked, not available for download", "Vérification impossible, téléchargement indisponible"),
    ("Nhà phát triển đã chặn hội thoại này. Bạn không gửi được tin.", "The developer has blocked this conversation. You cannot send messages.", "Le développeur a bloqué cette conversation. Vous ne pouvez pas envoyer de messages."),
    ("Tin quá dài: tối đa 5.000 ký tự.", "Message too long: 5,000 characters at most.", "Message trop long : 5 000 caractères au maximum."),
    ("Hãy nhập nội dung tin nhắn.", "Please type a message.", "Veuillez saisir un message."),
    ("Bạn gửi quá nhanh. Hãy chờ một phút rồi gửi lại.", "You are sending too fast. Wait a minute and try again.", "Vous envoyez trop vite. Attendez une minute puis réessayez."),
    ("Bạn không tham gia hội thoại này.", "You are not a participant in this conversation.", "Vous ne participez pas à cette conversation."),
    ("Không tìm thấy hội thoại.", "Conversation not found.", "Conversation introuvable."),
    ("Không gửi hoặc tải được tin nhắn. Hãy thử lại.", "Could not send or load messages. Please try again.", "Impossible d'envoyer ou de charger les messages. Réessayez."),
    ("Dự án", "Project", "Projet"),
    ("Trực tiếp", "Direct", "Direct"),
    ("Quản trị V-Eco", "V-Eco admin", "Administration V-Eco"),
    ("Mở tệp", "Open file", "Ouvrir le fichier"),
    ("Mở bằng trình duyệt", "Open in the browser", "Ouvrir dans le navigateur"),
    ("Tải lại", "Reload", "Recharger"),
    ("Chưa có hội thoại nào. Bấm \"Nhắn nhà phát triển\" ở trang app trên web để bắt đầu.", "No conversations yet. Click \"Message the developer\" on an app page on the web to start one.", "Aucune conversation pour l'instant. Cliquez sur « Écrire au développeur » sur la page d'une app sur le web pour commencer."),
    ("Chọn một hội thoại để xem tin nhắn.", "Select a conversation to see its messages.", "Sélectionnez une conversation pour voir ses messages."),
    ("Mở trên web", "Open on the web", "Ouvrir sur le web"),
    ("Mở hội thoại trên web, nơi gửi được tệp đính kèm", "Open the conversation on the web, where you can send attachments", "Ouvrir la conversation sur le web, où vous pouvez envoyer des pièces jointes"),
    ("Chưa có tin nhắn nào. Hãy gửi lời chào.", "No messages yet. Say hello.", "Aucun message pour l'instant. Dites bonjour."),
    ("Nhập tin nhắn... (Ctrl+Enter để gửi)", "Type a message... (Ctrl+Enter to send)", "Saisissez un message... (Ctrl+Entrée pour envoyer)"),
    ("Gửi", "Send", "Envoyer"),
    ("Gửi tệp đính kèm trên web", "Send an attachment on the web", "Envoyer une pièce jointe sur le web"),
    ("Tệp đính kèm chỉ gửi được trên web", "Attachments can only be sent on the web", "Les pièces jointes ne peuvent être envoyées que sur le web"),
    ("Đăng nhập để nhắn tin với nhà phát triển và bên nhận dự án của bạn.", "Sign in to message developers and the teams working on your projects.", "Connectez-vous pour écrire aux développeurs et aux prestataires de vos projets."),
    ("Khám phá", "Discover", "Découvrir"),
    ("Danh mục", "Categories", "Catégories"),
    ("Tìm kiếm", "Search", "Rechercher"),
    ("Xem tất cả", "See all", "Tout voir"),
    ("Nổi bật", "Featured", "À la une"),
    ("Mở được cả khi không có mạng.", "Opens even when you are offline.", "S'ouvre même hors ligne."),
    ("Tất cả · {}", "All · {}", "Toutes · {}"),
    ("Có bản mới · {}", "Update available · {}", "Mise à jour disponible · {}"),
    ("Phần mềm do người Việt làm, kiểm tra trước khi cài.", "Software made in Vietnam, checked before you install.", "Des logiciels faits au Vietnam, vérifiés avant l'installation."),
    ("{} · {} app", "{} · {} apps", "{} · {} apps"),
    ("Có sẵn · {}", "Available · {}", "Disponibles · {}"),
    ("Mọi app đã là bản mới nhất.", "All your apps are up to date.", "Toutes vos apps sont à jour."),
    ("Tự động cập nhật app", "Update apps automatically", "Mettre à jour les apps automatiquement"),
    ("Kiểm tra khi mở và mỗi 6 giờ", "Checks at startup and every 6 hours", "Vérifie au démarrage et toutes les 6 heures"),
    ("Kết quả cho “{}”", "Results for “{}”", "Résultats pour « {} »"),
    ("{} bản cập nhật", "{} updates", "{} mises à jour"),
    ("Đã cài {}", "Installed {}", "Installée : {}"),
    ("Bảo mật", "Security", "Sécurité"),
    ("Ký TUF", "TUF signed", "Signé TUF"),
    ("Kiểm trước khi cài", "Checked before install", "Vérifié avant l'installation"),
    ("Quyền trên máy", "Permissions on this computer", "Autorisations sur cet ordinateur"),
    ("Cập nhật tất cả", "Update all", "Tout mettre à jour"),
    ("{} → {}", "{} → {}", "{} → {}"),
    ("Đăng nhập để cài và mua app.", "Sign in to install and buy apps.", "Connectez-vous pour installer et acheter des apps."),
    ("Cài {}?", "Install {}?", "Installer {} ?"),
    ("Xem trước", "Preview", "Aperçu"),
    ("Chưa tải được ảnh.", "Couldn't load the images.", "Impossible de charger les images."),
    ("Thử lại", "Try again", "Réessayer"),
    ("{} ảnh", "{} images", "{} images"),
    ("Ảnh {} / {}", "Image {} of {}", "Image {} sur {}"),
    ("Trạng thái", "Status", "Statut"),
    ("Chưa cài được", "Not installable yet", "Pas encore installable"),
    ("Dự kiến có", "Planned features", "Fonctionnalités prévues"),
    ("Thông tin có thể thay đổi trước khi ra mắt.", "Details may change before launch.", "Les informations peuvent changer avant la sortie."),
    ("Khi ra mắt, mọi bản phát hành đều được ký số và quét bảo mật như các ứng dụng khác trong Cửa hàng.", "At launch, every release is signed and security-scanned like every other app in the Store.", "À la sortie, chaque version est signée et analysée comme toutes les autres apps de la boutique."),
    ("Sắp ra mắt khác", "More coming soon", "Autres apps à venir"),
    ("Ảnh chụp màn hình sẽ có khi app ra mắt.", "Screenshots will be available at launch.", "Les captures d'écran seront disponibles à la sortie."),
    ("{} tính năng", "{} features", "{} fonctionnalités"),
    ("{} nhóm", "{} groups", "{} groupes"),
    ("Cài được ngay khi phát hành", "Installable as soon as it's released", "Installable dès sa sortie"),
    ("Tạm dừng trình chiếu", "Pause slideshow", "Mettre le diaporama en pause"),
    ("Tiếp tục trình chiếu", "Resume slideshow", "Reprendre le diaporama"),
    ("Ứng dụng", "Apps", "Applications"),
    ("Thêm · {}", "More · {}", "Plus · {}"),
    ("Hiệu ứng chuyển động", "Motion effects", "Effets d'animation"),
    ("Icon menu, trình chiếu tự chuyển, lật trang", "Menu icons, slideshow autoplay, page turns", "Icônes du menu, diaporama automatique, changement de page"),
    ("Thư viện của bạn đang trống", "Your library is empty", "Votre bibliothèque est vide"),
    ("Cài app từ Cửa hàng: app sẽ hiện ở đây và mở được cả khi không có mạng.", "Install apps from the Store: they show up here and open even offline.", "Installez des apps depuis la boutique : elles apparaissent ici et s'ouvrent même hors ligne."),
    ("Khám phá ứng dụng", "Discover apps", "Découvrir des apps"),
    ("Xem tất cả ứng dụng", "See all apps", "Voir toutes les apps"),
    ("Gợi ý cho bạn", "Suggested for you", "Suggestions pour vous"),
    ("Đóng", "Close", "Fermer"),
    ("Khôi phục", "Restore", "Restaurer"),
    ("Phóng to", "Maximize", "Agrandir"),
    ("Thu nhỏ", "Minimize", "Réduire"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> usize {
        s.matches("{}").count()
    }

    #[test]
    fn translate_and_fill() {
        assert_eq!(translate(Language::En, "Thư viện"), "Library");
        assert_eq!(translate(Language::Fr, "Cài"), "Installer");
        assert_eq!(translate(Language::Vi, "Thư viện"), "Thư viện");
        // Chưa có trong bảng: giữ tiếng Việt.
        assert_eq!(
            translate(Language::En, "Chuỗi chưa dịch"),
            "Chuỗi chưa dịch"
        );
        assert_eq!(
            fill(
                translate(Language::Fr, "Đã cài {} {}"),
                &[&"kibi", &"0.3.3"]
            ),
            "kibi 0.3.3 installée"
        );
        assert_eq!(fill("{} và {}", &[&1]), "1 và ");
        for lang in Language::ALL {
            assert!(!lang.native_name().is_empty());
        }
    }

    /// Scenario "Đổi sang tiếng Pháp" (phần chuỗi).
    #[test]
    fn french_labels_from_the_spec() {
        assert_eq!(translate(Language::Fr, "Mọi nhóm"), "Toutes les catégories");
        assert_eq!(translate(Language::Fr, "Năng suất"), "Productivité");
        for (vi, en) in [
            ("Thư viện", "Library"),
            ("Cửa hàng", "Store"),
            ("Thông báo", "Notifications"),
            ("Cài đặt", "Settings"),
        ] {
            assert_eq!(translate(Language::En, vi), en);
        }
    }

    /// Scenario "Đổi sang tiếng Nhật" (phần chuỗi): thanh bên.
    #[test]
    fn japanese_sidebar_labels() {
        for (vi, ja) in [
            ("Thư viện", "ライブラリ"),
            ("Cửa hàng", "ストア"),
            ("Thông báo", "通知"),
            ("Cài đặt", "設定"),
        ] {
            assert_eq!(translate(Language::Ja, vi), ja);
        }
        assert_eq!(serde_json::to_string(&Language::Ja).unwrap(), "\"ja\"");
        set_language(Language::Ja);
        assert_eq!(language(), Language::Ja);
        set_language(Language::Vi);
    }

    /// Mọi khóa có bản tiếng Nhật, cùng số `{}`, và bảng tiếng Nhật không có khóa thừa.
    #[test]
    fn japanese_table_matches() {
        let mut missing = Vec::new();
        for (vi, _, _) in TABLE {
            match ja_table().get(vi) {
                None => missing.push(*vi),
                Some(ja) => {
                    assert!(!ja.is_empty(), "bản tiếng Nhật rỗng: {vi}");
                    assert_eq!(
                        placeholders(ja),
                        placeholders(vi),
                        "số {{}} của bản tiếng Nhật: {vi}"
                    );
                }
            }
        }
        assert!(
            missing.is_empty(),
            "thiếu bản tiếng Nhật:
{}",
            missing.join(
                "
"
            )
        );
        assert_eq!(
            JA.len(),
            TABLE.len(),
            "bảng tiếng Nhật có khóa thừa hoặc trùng"
        );
        for (vi, _) in JA {
            assert!(
                table().contains_key(vi),
                "khóa tiếng Nhật không có trong TABLE: {vi}"
            );
        }
    }

    #[test]
    fn table_is_consistent() {
        let mut seen = std::collections::HashSet::new();
        for (vi, en, fr) in TABLE {
            assert!(seen.insert(*vi), "trùng khóa: {vi}");
            assert!(!en.is_empty() && !fr.is_empty(), "thiếu bản dịch: {vi}");
            let n = placeholders(vi);
            assert_eq!(placeholders(en), n, "số {{}} của bản tiếng Anh: {vi}");
            assert_eq!(placeholders(fr), n, "số {{}} của bản tiếng Pháp: {vi}");
        }
    }

    /// Chuỗi trong lời gọi `t("…")` / `tf("…", …)` của một tệp mã.
    fn keys_in(src: &str) -> Vec<String> {
        let mut out = Vec::new();
        for marker in ["t(\"", "tf(\""] {
            let mut rest = src;
            while let Some(i) = rest.find(marker) {
                // Bỏ qua tên hàm khác kết thúc bằng t( (ví dụ "print(\"").
                let before = rest[..i].chars().last();
                rest = &rest[i + marker.len()..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let mut key = String::new();
                let mut chars = rest.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some(n) = chars.next() {
                                key.push(n);
                            }
                        }
                        '"' => break,
                        c => key.push(c),
                    }
                }
                out.push(key);
            }
        }
        out
    }

    const SOURCES: [(&str, &str); 5] = [
        ("chat.rs", include_str!("chat.rs")),
        ("main.rs", include_str!("main.rs")),
        ("library.rs", include_str!("library.rs")),
        ("prefs.rs", include_str!("prefs.rs")),
        ("style.rs", include_str!("style.rs")),
    ];

    /// Scenario "Thiếu bản dịch": mọi chuỗi gọi qua `t`/`tf` đều có trong bảng.
    #[test]
    fn every_ui_string_has_translations() {
        let mut missing = Vec::new();
        let mut count = 0;
        for (file, src) in SOURCES {
            for key in keys_in(src) {
                count += 1;
                if !table().contains_key(key.as_str()) {
                    missing.push(format!("{file}: {key}"));
                }
            }
        }
        assert!(count > 100, "chỉ tìm thấy {count} chuỗi");
        assert!(missing.is_empty(), "chưa dịch:\n{}", missing.join("\n"));
    }

    /// Không còn chuỗi có dấu tiếng Việt nằm ngoài `t`/`tf` trong mã giao diện (trừ nhật ký
    /// `eprintln!`, `expect` và chú thích). Lời gọi có thể trải qua nhiều dòng sau `cargo fmt`.
    #[test]
    fn no_untranslated_literals_in_main() {
        let src = include_str!("main.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap_or(src.len())];
        let allowed = |c: char| c.is_ascii() || "‹›•·–".contains(c);
        let mut offenders = Vec::new();
        let mut i = 0;
        let bytes = code.as_bytes();
        while let Some(off) = code[i..].find('"') {
            let start = i + off;
            let line_start = code[..start].rfind('\n').map_or(0, |p| p + 1);
            let line_end = code[start..].find('\n').map_or(code.len(), |p| start + p);
            let line = &code[line_start..line_end];
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || line.contains("eprintln!") || line.contains(".expect(")
            {
                i = line_end;
                continue;
            }
            // Chuỗi ký tự '"'.
            if start > 0 && bytes[start - 1] == b'\'' {
                i = start + 1;
                continue;
            }
            let mut end = start + 1;
            while end < code.len() {
                match bytes[end] {
                    b'\\' => end += 2,
                    b'"' => break,
                    _ => end += 1,
                }
            }
            let lit = &code[start + 1..end];
            let before = code[..start].trim_end();
            // `t(` / `tf(` là lời gọi riêng, không phải đuôi của tên khác (ví dụ `hint_text(`).
            let wrapped = ["t(", "tf("].iter().any(|f| {
                before.ends_with(f)
                    && !before[..before.len() - f.len()]
                        .ends_with(|c: char| c.is_alphanumeric() || c == '_')
            });
            if !wrapped && !lit.chars().all(allowed) {
                offenders.push(lit.to_owned());
            }
            i = end + 1;
        }
        assert!(
            offenders.is_empty(),
            "chuỗi chưa đi qua t():\n{}",
            offenders.join("\n")
        );
    }
}
