# Câu hỏi còn mở

Ghi lại những điểm spec chưa rõ hoặc cần chủ dự án quyết định (theo AGENTS.md).

## Nhóm 2: tài khoản

1. **Nhà cung cấp thử thách chống bot cho production.** Hiện chỉ có thử thách thử nghiệm
   (ô đánh dấu) cho dev và CI; production bị chặn khởi động cho tới khi chọn nhà cung cấp
   thật. Ứng viên: Cloudflare Turnstile, hCaptcha. Cần chọn và cân nhắc việc gửi dữ liệu
   ra nước ngoài (spec platform-support, "Lưu trữ dữ liệu").
2. **Khôi phục mật khẩu dùng mã, không dùng liên kết.** Spec ghi "liên kết email dùng một
   lần, có hạn 30 phút". Kratos chỉ cho một thời hạn chung cho mọi liên kết (xác minh email
   cần 24 giờ), nên khôi phục dùng **mã 30 phút** gửi qua email. Mức an toàn tương đương.
   Cần xác nhận, hoặc sửa spec cho khớp.
3. **Bộ đếm đăng nhập sai nằm trong bộ nhớ.** Đúng khi chạy một bản veco-server. Khi chạy
   nhiều bản cần chuyển sang Valkey (đã có trong hạ tầng dev).
4. **Đăng nhập Google và GitHub (task 2.3).** Cần chủ dự án tạo ứng dụng OAuth trên Google
   Cloud Console và GitHub (Settings → Developer settings → OAuth Apps), với địa chỉ chuyển
   hướng `http://127.0.0.1:4433/self-service/methods/oidc/callback/google` (và `.../github`)
   cho dev, rồi cung cấp client ID và secret qua biến môi trường. Không đưa secret vào mã nguồn.
   Cập nhật 1.13.0: phần lập trình đã xong và được kiểm với nhà cung cấp OIDC giả. Chỉ còn đặt
   `SELFSERVICE_METHODS_OIDC_CONFIG_PROVIDERS` cho Kratos khi có client ID thật (README, mục Cấu hình).
5. **Passkey khi phát triển.** WebAuthn không chạy trên địa chỉ IP, nên muốn thử passkey ở máy
   cần chuyển dev sang tên miền `localhost` (Kratos, veco-server, cookie). Có làm ngay không?
6. **Kratos ở staging và production dùng PostgreSQL.** Dev dùng SQLite, vốn báo
   "database table is locked" khi ghi đồng thời (test E2E vì vậy chạy lần lượt). CI dùng PostgreSQL
   từ ngày 27/12/2026 (mục 120).

## Nhóm 3: dữ liệu người dùng và đồng ý

7. **Chính sách quyền riêng tư và điều khoản sử dụng (task 3.6)** cần luật sư soạn và rà soát
   theo pháp luật Việt Nam về bảo vệ dữ liệu cá nhân. Mã nguồn chưa có văn bản này.
8. **Đăng ký webhook và scope của app** hiện được tạo trực tiếp qua API quản trị Hydra và bảng
   `app_webhooks` (dùng trong test). Cổng nhà phát triển (nhóm 8) sẽ ghi các thông tin này từ
   `f-app.toml`.
9. **File xuất dữ liệu lưu trong PostgreSQL** (cột `bytea`). Khi dữ liệu lớn (dự án VietBuilder),
   nên chuyển sang kho đối tượng (design D11).

## Nhóm 4: bảo mật

10. **Bộ đếm giới hạn tần suất nằm trong bộ nhớ** (giống bộ đếm đăng nhập sai). Khi chạy nhiều bản
    veco-server cần chuyển sang Valkey. Ngưỡng mặc định: 1200 yêu cầu/phút mỗi IP, 1200 lần/phút
    mỗi app và 120 lần/phút mỗi người dùng ở `/v1/me`. Cần chốt ngưỡng cho production.
11. **Vai trò cơ sở dữ liệu ở production**: veco-server phải kết nối bằng vai trò không được
    `ALTER TABLE`/`DISABLE TRIGGER`, nếu không trigger bảo vệ nhật ký kiểm toán có thể bị tắt.
12. **Thời hạn thông báo sự cố** trong `docs/security/incident-response.md` (hiện ghi 72 giờ theo
    Nghị định 13/2023/NĐ-CP) cần luật sư xác nhận theo văn bản đang có hiệu lực.
13. **TLS**: veco-server chạy sau proxy TLS (ví dụ của nhà cung cấp đám mây). Quét cấu hình TLS 1.2+
    làm khi có staging.

## Nhóm 5: phân phối và chuỗi tin cậy

14. **Người giữ khóa root**: cần chỉ định 3 người (khác bộ phận, không cùng đi công tác) và thiết bị
    giữ khóa (USB HSM hay máy ngoại tuyến mã hóa đĩa) trước buổi ký root thật và buổi diễn tập 5.3.
15. **KMS cho khóa targets, snapshot, timestamp**: phụ thuộc nhà cung cấp hạ tầng (task 1.4).
    `tough` có sẵn nguồn khóa cho AWS KMS; nếu chọn nhà cung cấp trong nước không có KMS tương thích
    thì cần HSM riêng.
16. **Thời hạn timestamp 1 giờ** (để thu hồi tới launcher trong 1 giờ kể cả khi bị đóng băng metadata)
    buộc máy chủ ký lại timestamp liên tục và launcher có đồng hồ đúng. Nếu máy người dùng lệch giờ
    hơn khoảng đó, launcher sẽ báo metadata hết hạn. Cần quyết định có nới lên (ví dụ 4 giờ) và
    chấp nhận cửa sổ đóng băng dài hơn không.

## Nhóm 6: VietLauncher

17. **Chứng thư ký mã cho launcher tự cập nhật**: spec yêu cầu bản cập nhật launcher ký Authenticode
    (Windows) và Developer ID + notarize (macOS). Cần mua chứng thư (EV code signing) và tài khoản
    Apple Developer trước khi làm task 6.6 (tự cập nhật, bộ cài ký mã, xác minh trên máy ảo sạch).
18. **Kiểm tra trên Windows 11 và macOS 13** (task 6.1): máy dev hiện là Windows 10 và chưa có máy Mac.
    Cần máy (hoặc runner CI có giao diện) để kiểm tra tay giao diện, Keychain và trình duyệt mặc định.
19. **Mở app khi người dùng chưa từng đồng ý**: mã khởi chạy không hiện được màn hình đồng ý nên trả
    `consent_required`, và app phải tự mở luồng đăng nhập qua trình duyệt một lần. Có muốn launcher
    tự mở màn hình đồng ý trong trình duyệt trước khi chạy app lần đầu không?
20. **Giới hạn kích thước gói**: hiện chỉ có độ dài đã ký trong TUF. Cần chốt dung lượng tối đa của
    một gói và tổng dung lượng sau giải nén (chống "zip bomb") khi làm kiểm duyệt (nhóm 9).
21. **Nguồn danh mục trong launcher**: trước khi có dịch vụ danh mục (nhóm 7), launcher lấy tên app,
    phiên bản và file chạy từ trường `custom` đã ký trong metadata TUF. Khi có dịch vụ danh mục, mô tả,
    ảnh và đánh giá lấy từ dịch vụ, còn thông tin cài đặt vẫn lấy từ TUF.

## Nhóm 7: danh mục Store

22. **"Đã cài" để được đánh giá** do launcher báo (`POST /v1/catalog/installs` bằng token của
    launcher), tức là người dùng tự khai. Có cần chặt hơn (ví dụ chỉ tính khi đã tải gói từ máy chủ
    phân phối, hoặc đã mở app ít nhất một lần) không?
23. **Danh sách danh mục** (Giáo dục, Công cụ, Âm nhạc...) hiện là chữ tự do do nhà phát triển ghi.
    Cần chốt danh sách cố định và tên tiếng Anh tương ứng trước khi làm cổng nhà phát triển (nhóm 8).
24. **Quyền quản trị**: hàng chờ báo cáo và việc gỡ app tạm dùng công cụ dòng lệnh `veco-catalog` trên
    máy chủ. Bảng quản trị có phân quyền (nhóm 14) cần biết ai là quản trị viên và có cần hai người
    duyệt cho việc gỡ app không.
25. **Một nhận xét cho mỗi người mỗi app** (viết lại thì cập nhật). Có cần giữ lịch sử các lần sửa,
    và nhận xét có gắn với phiên bản app đang dùng không?

## Nhóm 8: cổng nhà phát triển

26. **Nội dung Thỏa thuận nhà phát triển**: cổng ghi phiên bản (`2026-11-01`) và thời điểm chấp
    nhận, nhưng văn bản thỏa thuận chưa có. Cần luật sư soạn (cùng điều khoản IP, chia sẻ doanh
    thu, chính sách nội dung) trước khi mở đăng ký thật.
27. **Mỗi người dùng thuộc tối đa một tài khoản nhà phát triển**. Có cần cho một người vừa có tài
    khoản cá nhân vừa là thành viên của tổ chức không?
28. **Xác minh tên miền không kiểm DNSSEC** và hỏi máy chủ DNS công cộng (`FECO_DNS_SERVERS`). Đủ cho
    dấu "Đã xác minh", hay cần thêm xác minh pháp nhân (đối chiếu mã số doanh nghiệp)?
29. **Passkey làm lớp xác thực thứ hai của nhà phát triển**: hiện chỉ TOTP được tính (task 2.4 cũng
    còn thiếu test passkey). Cần phân biệt được passkey đã đăng ký thật trong Kratos.
30. **Xác minh mật mã chữ ký mã**: bước nộp chỉ kiểm tệp chạy có mang chữ ký. Khâu kiểm duyệt
    (task 9.1) cần máy Windows (`signtool verify`) và macOS (`codesign`, `spctl`, `stapler`) để
    xác minh chữ ký, chuỗi chứng thư và notarize. Cần quyết định hạ tầng cho hai máy quét này.
31. **App trả phí**: manifest chưa có giá; mọi app phát hành qua cổng hiện miễn phí. Giá và chia sẻ
    doanh thu thuộc nhóm thanh toán (12–13).
32. **Kho gói**: gói tải lên nằm trên đĩa của máy chủ (`FECO_PACKAGE_DIR`). Production cần lưu trữ
    đối tượng (S3 tương thích) và phân phối `targets/` của TUF qua CDN; phụ thuộc task 1.4.
33. **Phát hành dần dựa trên mã thiết bị ngẫu nhiên của launcher** (không gắn tài khoản). Người dùng
    có nhiều máy có thể nhận bản khác nhau trên mỗi máy. Có chấp nhận không, hay chia nhóm theo
    tài khoản?

## Nhóm 9: kiểm duyệt

34. **Dịch vụ quét thương mại** (design D6): cần chọn nhà cung cấp có hợp đồng cho phép dùng thương
    mại. Hiện hai engine là engine chữ ký của V-Eco (EICAR và cơ sở dữ liệu SHA-256) và ClamAV; engine
    chữ ký chỉ bắt được mẫu đã biết, nên production cần thêm dịch vụ thương mại.
35. **ClamAV là GPL-2.0**: chạy thành dịch vụ riêng, không phân phối cho người dùng, nhưng phải ghi
    vào `third_party/license-exceptions.toml` (kèm người duyệt và ngày) khi đưa ảnh container
    ClamAV vào hạ tầng. Ai là người duyệt ngoại lệ này?
    - `deploy/docker-compose.yml` (01/12/2026) đã dùng ảnh `clamav/clamav:1.4` nhưng chưa có
      mục trong `third_party/native.toml` vì ngoại lệ chưa được duyệt; `veco-license-check` cũng
      chưa đọc tệp compose này. Khi có người duyệt: thêm ngoại lệ, mục ClamAV và cho công cụ kiểm
      cả `deploy/docker-compose.yml`.
36. **Máy ảo dùng một lần** cho job quét và cho người duyệt chạy thử app: phụ thuộc nhà cung cấp hạ
    tầng (task 1.4). Hiện job chạy phân tích tĩnh trong tiến trình worker, không chạy tệp nào.
37. **Tạm khóa khi phát hiện mã độc** chặn tạo app và nộp phiên bản, nhưng các bản đang phát hành của
    tài khoản vẫn còn. Có thu hồi luôn mọi bản đang phát hành của tài khoản đó không, hay chờ điều tra?
38. **Mục tiêu 3 ngày làm việc cho 90% lượt duyệt thủ công**: cần lịch ngày làm việc (ngày lễ Việt
    Nam) và bảng quản trị có số liệu thời gian duyệt (nhóm 14) để đo và cảnh báo.
39. **Người duyệt** hiện ghi tên qua biến `FECO_REVIEWER` của công cụ dòng lệnh. Bảng quản trị cần
    vai trò người duyệt (có quyền duyệt nhưng không quản trị toàn hệ thống) và có cần hai người cho
    thao tác gỡ khẩn cấp không (đã hỏi ở câu 24).

## Nhóm 10: V-SDK

40. **Binding Python dùng `ctypes`, không dùng PyO3** như design D7: `ctypes` gọi thẳng thư viện C ABI
    (một thư viện dùng cho mọi phiên bản Python, không cần biên dịch lại cho từng bản, và chính C ABI
    cũng được kiểm qua đó). Đổi lại, gói Python phải kèm thư viện `fsdk_c` cho từng nền tảng. Có chấp
    nhận thay đổi này không? Tương tự, header `fsdk.h` đang viết tay thay vì sinh bằng `cbindgen`;
    có cần CI sinh lại và so sánh header không?
41. **Sandbox cho app mẫu** (task 10.2): app mẫu đang được kiểm trên hạ tầng dev cô lập của lần chạy
    test. Môi trường sandbox dành cho nhà phát triển (task 8.6) chưa có; khi có, V-SDK cần một cấu
    hình trỏ tới sandbox (địa chỉ issuer và máy chủ riêng).
42. **Quyền sử dụng** hiện được cấp bằng tay (`veco-catalog grant`). Nhóm 12–13 sẽ cấp tự động khi bàn
    giao đơn xây app hay thanh toán. Cần chốt: một người có thể có nhiều quyền cùng loại từ nhiều
    nguồn không (hiện mỗi loại một bản ghi), và gói thuê bao hết hạn thì có gửi
    `entitlement.changed` không (hiện chỉ gửi khi cấp hoặc thu hồi).
43. **Gói TypeScript** chạy thẳng tệp `.ts` trên Node.js ≥ 22.6 và chỉ có luồng đăng nhập qua máy chủ
    loopback (app desktop). Design D7 muốn chạy được cả trong trình duyệt: cần luồng chuyển hướng
    trong trình duyệt và nơi giữ refresh token an toàn. Khi phát hành lên npm cần dựng sang
    JavaScript, và cần xác nhận ai giữ tên `@f-eco` trên npm.
44. **Báo lỗi khi app gặp sự cố** chỉ gửi phiên bản (đếm số lần), không gửi stack trace hay thông tin
    máy, để không thu thập dữ liệu cá nhân. Nhà phát triển có cần thêm thông tin (ví dụ hệ điều
    hành) không, và có cần người dùng đồng ý riêng không?
45. **Ngừng hỗ trợ phiên bản API**: chính sách giữ ít nhất 12 tháng đã ghi trong tài liệu, nhưng chưa
    có phiên bản nào bị ngừng nên header `Deprecation`/`Sunset` chưa được gắn. Ai quyết định và
    thông báo ngừng hỗ trợ (email cho nhà phát triển có app đang gọi phiên bản đó)?

## Nhóm 11: VietBuilder

46. **VietBuilder là Cargo workspace riêng** trong `clients/f-builder` (repo vẫn là một, nhưng có hai
    `Cargo.lock`): giữ nguyên edition 2024, `[patch]` wgpu-hal, profile và `xtask` của bản gốc để còn
    lấy bản sửa từ Craft Anything (`git subtree pull`). Có chấp nhận hai lockfile không?
47. **Định danh ứng dụng** `io.github.thanhlnt3.f-builder` (bundle id macOS, mã Windows, thư mục dữ
    liệu) dựa trên tài khoản GitHub vì V-Eco chưa có tên miền. Khi có tên miền chính thức, đổi trước
    lần phát hành đầu (đổi sau sẽ mất cài đặt cũ của người dùng).
48. **Cửa sổ DMG trên macOS**: `packaging/macos/dmg/DS_Store` của bản gốc mang tên ổ đĩa cũ nên đã
    gỡ; cần dựng lại bằng `generate.py` (cần resvg, `ds_store`, `mac_alias`) khi làm đóng gói macOS.
49. **"Chạy mã do agent tạo"** (spec app-builder, "Chạy lệnh có kiểm soát"): VietBuilder hỏi trước khi
    chạy app (`cargo run`, `node app.js`, `python main.py`…), nhưng vẫn cho chạy bản dựng và test, và
    lần chạy app để chụp màn hình hay tự kiểm tra (`--screenshot`, `--self-test`) vì đó là bước Kiểm
    tra của chính VietBuilder. Cách hiểu này có đúng ý spec không?
50. **Một xác nhận cho hai việc**: xác nhận "phần mềm của tôi / tôi có quyền phân tích" khi đọc sâu
    cũng cho phép dùng tên sản phẩm tham khảo trong app mới. Có cần tách thành hai xác nhận không?
51. **Nộp từ VietBuilder** dùng token nhà phát triển (tạo ở cổng, lưu trong kho bảo mật) thay vì đăng nhập
    V-Eco bằng V-SDK như design D8 nói, vì API nộp của cổng dùng token nhà phát triển. Có cần cổng nhận
    access token OAuth (scope nhà phát triển) để VietBuilder đăng nhập một lần không?
52. **Gói nộp** hiện chỉ có tệp chạy chính của app (đủ cho app Rust một tệp). App có tài nguyên, thư
    viện kèm (Electron, Godot, Python) cần quy ước thư mục đóng gói trong `f-app.toml` hoặc `dist/`.
53. **Đơn "Nhờ V-Eco xây hộ"** được tạo nháp trong thư mục dự án; gửi đơn chờ API đơn hàng của nhóm 12
    (đính kèm spec, mã nguồn, giới hạn kích thước).

## Nhóm 12: Đơn xây app theo yêu cầu

54. **Việc của đội V-Eco** (báo giá, bàn giao, trả lời, giải quyết tranh chấp, đánh dấu thanh toán)
    tạm làm bằng `veco-catalog order-*` cho tới khi có bảng quản trị (nhóm 14). Kết quả thanh toán
    (`order-paid`) sẽ do cổng thanh toán của nhóm 13 gọi. Gửi đơn từ VietBuilder (task 11.6) cần một
    API đơn hàng dùng token (hiện chỉ có biểu mẫu web với phiên đăng nhập); cần chốt cách xác thực.
55. **App riêng tư chỉ ẩn, chưa khóa**: Store và VietLauncher chỉ hiện bản build bàn giao cho khách
    hàng của đơn, nhưng metadata TUF và gói trên máy chủ phân phối vẫn công khai (ai biết tên target
    thì tải được). Nếu mã nguồn hay bản build cần bí mật trước khi trả đủ, cần tải gói có xác thực
    hoặc mã hóa gói theo khách hàng. Cần quyết định. Ngoài ra app phải được đặt riêng tư
    (`veco-catalog private`) trước khi phát hành phiên bản đầu, để cờ riêng tư có trong chữ ký TUF.
56. **Ngày làm việc** (hạn báo giá 3 ngày, phản hồi tranh chấp 2 ngày) hiện chỉ bỏ thứ Bảy và Chủ
    nhật, chưa trừ ngày lễ Việt Nam (như câu 38). Hạn chỉ được nhắc trong email, chưa có cảnh báo khi
    đội V-Eco trễ hạn.
57. **Một số quy tắc chưa rõ trong spec, đang làm như sau**: báo giá cần ít nhất hai mốc (mốc đầu là
    đặt cọc ≤ 30%); hủy sau đặt cọc giữ tiền đặt cọc khi `started_at` đã có, kể cả khi mốc 1 chưa
    bàn giao; hoàn một phần khi tranh chấp phải lớn hơn 0 và nhỏ hơn giá mốc; tệp kèm mỗi tin nhắn
    tối đa 50 MB; yêu cầu sửa không cần đính kèm. Đơn tự nghiệm thu mốc cuối sau 14 ngày cũng
    chuyển "Hoàn tất" như khi khách nghiệm thu.
58. **Điều khoản dịch vụ xây app** (`/policy/custom-build`) là bản nháp do tôi viết theo spec, cần
    luật sư rà soát (task 12.6): đặc biệt điều khoản giữ tiền đặt cọc, quyền sở hữu mã nguồn mặc
    định, thuế trong giá, và việc tự nghiệm thu sau 14 ngày. Đổi nội dung thì tăng `TOS_VERSION`;
    đơn cũ giữ phiên bản đã chấp nhận.

## Nhóm 13: Thanh toán và hóa đơn

59. **ZaloPay là cổng đầu tiên** (chủ dự án chọn ngày 11/11/2026), thay VNPAY và MoMo trong design
    D9; hai cổng này thêm sau qua adapter nếu cần. Bộ khóa sandbox mẫu `app_id` 2553 trong tài liệu
    ZaloPay đã cũ (cổng báo "Chữ ký không hợp lệ"); bộ mẫu 2554 dùng được. V-Eco nên có tài khoản
    sandbox riêng (đăng ký qua nhóm hỗ trợ của ZaloPay bằng số điện thoại và email) và khóa
    production khi ký hợp đồng. Khóa chỉ đặt qua biến môi trường, không có trong mã nguồn.
60. **Callback cần địa chỉ công khai**: ZaloPay không gọi được `127.0.0.1`, nên ở máy dev giao dịch
    được cập nhật nhờ truy vấn chủ động (mỗi phút, và khi khách quay về trang chuyển hướng). Cần
    staging có HTTPS công khai để thử callback thật, và một ví sandbox ZaloPay để thử hoàn tiền trên
    giao dịch đã trả thật. Mã phương thức `preferred_payment_method` (`vietqr`, `domestic_card`,
    `zalopay_wallet`, `international_card`) mới được sandbox chấp nhận khi tạo đơn, chưa kiểm
    trang cổng hiện đúng phương thức.
61. **Đối soát**: ZaloPay không công bố API báo cáo giao dịch, nên đối soát hằng ngày truy vấn từng
    giao dịch V-Eco đã tạo trong ngày. Cách này không phát hiện giao dịch có trên cổng mà V-Eco
    không hề tạo. Nếu hợp đồng có file đối soát (SFTP hoặc cổng merchant), cần thêm bước đọc file.
62. **Hóa đơn điện tử**: hiện là bản nháp nội bộ (HTML, ghi rõ "BẢN NHÁP"). Cần chọn nhà cung cấp
    (VNPT Invoice, Viettel S-Invoice, MISA meInvoice...), thông tin pháp lý của người bán (tên, mã
    số thuế, địa chỉ), thuế suất GTGT của dịch vụ xây phần mềm (có thể thuộc diện không chịu thuế,
    cần kế toán xác nhận), và quy trình ký số. Hóa đơn hiện ghi "đã gồm thuế" theo spec.
63. **Người phê duyệt hoàn tiền** tạm xác định bằng `FECO_REVIEWER` của `veco-catalog`, chưa chống
    giả mạo; bảng quản trị có passkey (nhóm 14) sẽ thay. Quy tắc đang dùng: lệnh của quản trị viên
    dưới 10.000.000 ₫ chạy ngay; từ 10.000.000 ₫ cần thêm một người khác; lệnh do hệ thống tạo khi
    khách hủy đơn cần một (hoặc hai) quản trị viên duyệt; hoàn tự động khi thu hai lần không cần
    duyệt, kể cả từ 10.000.000 ₫, và quản trị viên được báo. Cần xác nhận.
64. **4 số cuối thẻ**: callback của ZaloPay không có thông tin thẻ, nên `card_last4` để trống. Phí
    giao dịch, phí hoàn (`refund_fee_amount`) chưa xử lý: V-Eco hoàn đúng số tiền yêu cầu.
    `veco-catalog order-paid` (ghi nhận tay) chỉ còn dùng được ngoài production.
65. **VNPAY và MoMo** (chủ dự án chọn thêm cả hai, 12/11/2026) đã có adapter theo tài liệu chính
    thức, mới thử với cổng giả. Cần khóa sandbox: VNPAY đăng ký ở `pay.vnpaytest.vn/dev-registration`
    (TmnCode và HashSecret gửi qua email), MoMo lấy ở cổng M4B. Điểm tài liệu chưa rõ, cần thử
    thật: thuật toán chữ ký của querydr và refund VNPAY (đang dùng HMAC-SHA512 như URL thanh toán),
    địa chỉ production của VNPAY, `orderId` trong truy vấn hoàn tiền MoMo, đơn vị `orderExpireTime`.
    IPN của VNPAY khai trong cổng merchant (không gửi theo từng giao dịch):
    `{FECO_PAYMENT_CALLBACK_BASE}v1/payments/vnpay/ipn`.
66. **Thử thật ZaloPay qua tunnel**: tạo đơn và chuyển sang trang sandbox chạy được, nhưng trình
    duyệt tích hợp chặn một tài nguyên của trang cổng nên tôi không trả được. Cần chủ dự án trả một
    giao dịch nhỏ trên trình duyệt của mình (ứng dụng ZaloPay sandbox hoặc thẻ thử) để kiểm callback
    thật và hoàn tiền. `FECO_PAYMENT_CALLBACK_BASE` cho phép callback qua tunnel hay staging.
67. **MISA meInvoice**: cần tài khoản (ClientID, ClientSecret ở developer.misa.vn; mã số thuế, ký
    hiệu hóa đơn đã đăng ký, chứng thư ký HSM). Chưa rõ trong tài liệu: cách đánh dấu điều chỉnh
    giảm (đang gửi `ReferenceType` 2 kèm số tiền dương của phần giảm), địa chỉ sandbox riêng (có vẻ
    theo tài khoản), định dạng `OrgInvDate`. Thuế suất đặt qua `FECO_MISA_VAT_RATE`.
68. **Bảng quản trị**: thành viên đầu tiên được thêm bằng `veco-catalog admin-set`; công cụ dòng lệnh
    vẫn làm được việc quản trị mà không qua passkey, nên chỉ người vận hành máy chủ được dùng (sẽ
    rút gọn khi bảng quản trị đủ chức năng). Kiểm passkey dựa trên `authentication_methods` của
    phiên Kratos (cần `webauthn`). Công cụ chạy thử app trong máy ảo chờ task 9.1.
69. **Thông báo** (đã xử lý phần tiếng Anh 13/11/2026: ngôn ngữ lấy từ trait `locale`, mọi thông
    báo người dùng có bản tiếng Anh; xem tasks.md 14.3): ngôn ngữ theo `traits.language`; mới có bản tiếng Anh cho báo giá, tin nhắn, cập
    nhật app, các thông báo khác vẫn tiếng Việt (task 15.1). Email cảnh báo bảo mật (đăng nhập lạ)
    vẫn gửi thẳng, chưa vào trung tâm thông báo. Liên kết hủy đăng ký không hết hạn.
70. **SPF, DKIM, DMARC**: chưa có tên miền. Khi có: chọn máy chủ chuyển tiếp SMTP ký DKIM (nhà cung
    cấp email giao dịch hoặc Postfix kèm OpenDKIM), đặt `FECO_SMTP_URL` dạng `smtps://`, thêm bản ghi
    theo `veco-catalog mail-dns <tên miền> <selector>` cho tới khi báo "đạt".

## Thay đổi improve-launcher-experience (giao diện launcher, app từ GitHub)

71. **Renderer của launcher đổi từ glow (OpenGL) sang wgpu.** Trên máy thử (Windows 10, NVIDIA RTX
    3060), eframe 0.37 với glow vẽ cửa sổ trắng hoàn toàn, kể cả bản VietLauncher 1.0.0 đã phát hành
    và một app eframe tối giản. wgpu (DirectX 12, Vulkan hoặc Metal) vẽ đúng. Cái giá là tệp chạy
    lớn hơn và nhiều thư viện phụ thuộc hơn (đều MIT hoặc Apache-2.0). Chủ dự án đồng ý phát hành
    bản vá: 1.0.1 (nhánh `release/1.0`) chỉ gồm bản sửa renderer và giờ địa phương.
72. **Biểu tượng app** (đã xử lý 15/11/2026: logo PNG tối đa 64 KB được ký trong metadata TUF và lưu trong danh mục, thay đổi launcher-logos-and-updates). Launcher dùng ô chữ cái đầu có màu theo mã app. Icon do nhà phát triển tải
    lên cần thêm một target TUF đã ký cho mỗi icon, và quy định kích thước, định dạng, kiểm duyệt.
    Có làm ở thay đổi sau không?
73. **App mã nguồn mở do người khác đóng gói.** Spec yêu cầu kèm giấy phép gốc. Chưa có quy định về
    tên và nhãn hiệu (ví dụ một nhóm đóng gói lại app nổi tiếng dưới tên gốc), hay việc có cần dự
    án gốc đồng ý không. Có cần chính sách nội dung riêng cho trường hợp này không?
74. **App terminal trên macOS** mở qua `open -a Terminal` nên không nhận được mã khởi chạy (biến môi
    trường không đi qua). Hiện `v-dev` chỉ cảnh báo. Có muốn launcher ghi mã ra một file tạm chỉ
    app đọc được không? Cách này cần thêm thiết kế bảo mật.
75. **Tên họa sĩ trong phong cách giao diện** (đã xử lý 14/11/2026: đổi sang tên phổ thông theo yêu
    cầu chủ dự án, thay đổi platform-roles) (launcher-personalization). Phong cách chỉ dùng
    bảng màu do V-Eco tự chọn, ghi "cảm hứng từ bảng màu", không dùng hình ảnh tác phẩm. Với họa
    sĩ Việt Nam (Tô Ngọc Vân, Bùi Xuân Phái, Nguyễn Gia Trí), quyền nhân thân về tên và quyền của
    người thừa kế cần luật sư xác nhận trước khi phát hành thương mại. Mã cài đặt (`to_ngoc_van`,
    …) không đổi nếu cần đổi tên hiển thị.
76. **Thông báo lỗi kỹ thuật chưa dịch.** Giao diện launcher có đủ tiếng Anh và tiếng Pháp, nhưng
    lỗi từ thư viện bên dưới (TUF, mạng, cài đặt gói) vẫn tiếng Việt. Có cần dịch luôn ở bản sau
    không?
77. **Sandbox MoMo trả 403 Forbidden** (13/11/2026). `test-payment.momo.vn` trả trang lỗi 403 của
    nginx cho mọi yêu cầu từ máy phát triển, kể cả trang gốc và khi dùng khóa thử công khai trong
    tài liệu MoMo. Có thể cổng chỉ mở cho địa chỉ IP đã đăng ký với tài khoản MoMo Business (M4B).
    Cần chủ dự án đăng ký M4B, khai địa chỉ IP máy chủ thử, rồi chạy
    `veco-catalog payments-check` và `cargo test -p feco-server --test momo_sandbox`
    (docs/payments-setup.md mục 4).
78. **Rà soát bản dịch tiếng Nhật** (web-ui-and-japanese). Chuỗi tiếng Nhật của VietLauncher
    (`clients/feco-launcher/src/i18n_ja.rs`) và trang web (`services/feco-server/src/i18n_ja.rs`)
    do nhóm phát triển dịch từ bản tiếng Anh, chưa có người bản ngữ đọc lại. Thông báo của Kratos
    và email vẫn tiếng Anh với người dùng chọn tiếng Nhật. Cần người bản ngữ rà soát trước khi mở
    cho người dùng Nhật, và quyết định có dịch email không.
79. **Tiếng Pháp trên web** (đã xử lý 15/11/2026: thêm tiếng Pháp cho web theo yêu cầu chủ dự án, thay đổi launcher-windows-and-web-profile; bản dịch chờ người bản ngữ rà soát như mục 78). VietLauncher có tiếng Pháp nhưng trang web chỉ có tiếng Việt, tiếng Anh
    và tiếng Nhật (theo yêu cầu thay đổi web-ui-and-japanese). Có cần thêm tiếng Pháp cho web để
    hai bên đồng nhất không?
80. **Đếm người dùng trên dashboard** (đã xử lý 15/11/2026: giữ số đếm 10 phút trong bộ nhớ của máy chủ, thay đổi launcher-windows-and-web-profile; khi chạy nhiều máy chủ, mỗi máy đếm riêng, chấp nhận được với con số tổng quan) gọi API danh sách danh tính của Kratos mỗi lần mở trang Tổng
    quan. Ổn với số người dùng nhỏ; khi lớn cần đếm định kỳ hoặc lưu số liệu. Chọn cách nào khi lên
    production?
81. **Giám sát từ bên ngoài cho trang trạng thái** (tasks.md 15.3). `/status` chạy trong
    veco-server nên không hiện được khi máy chủ hay cơ sở dữ liệu ngừng hẳn. Production cần một
    dịch vụ giám sát đặt ở nơi khác (tự dựng hay dịch vụ thuê) gọi `/healthz` và `/status.json`
    mỗi phút và báo cho người trực. Chọn dịch vụ nào, ai trực?
82. **Rà soát pháp lý về lưu trữ và chuyển dữ liệu ra nước ngoài** (tasks.md 15.4). Bản nháp
    `docs/legal/data-inventory.md` liệt kê dữ liệu, nơi lưu và các luồng có thể ra nước ngoài (email,
    AI, hạ tầng chưa chọn). Cần luật sư xác nhận văn bản áp dụng, lập hồ sơ đánh giá tác động và
    hồ sơ chuyển dữ liệu ra nước ngoài trước khi ra mắt. Task 15.4 chưa đánh dấu xong.
83. **Kiểm thử xâm nhập độc lập** (tasks.md 15.6) cần một đơn vị bên ngoài. Phạm vi đề xuất:
    trang web và API của veco-server, luồng OAuth/OIDC, VietLauncher (cập nhật TUF, mã khởi chạy,
    API cục bộ), cổng nhà phát triển (tải gói), webhook thanh toán. Chủ dự án chọn đơn vị và thời
    điểm nào?
84. **Kiểm thử tải trên máy chủ thật.** Biên bản ngày 15/11/2026 đo trên một máy dev (máy tạo tải
    và máy chủ chung một máy, Kratos và Hydra dùng SQLite). Cần chạy lại trên hạ tầng staging giống
    production trước khi ra mắt.

## Thay đổi fcoin-wallet-and-marketplace và launcher-logos-and-updates (bản 1.6.0)

85. **Pháp lý của V-Coin.** V-Coin không phải tiền mã hóa hay tài sản số; đó là số dư trả trước chỉ
    dùng trong V-Eco. Nhưng V-Coin rút được ra tiền thật (hoàn về giao dịch nạp, hoặc chuyển khoản).
    Vì vậy cần luật sư xác nhận trước khi mở cho người dùng thật:
    - có cần giấy phép dịch vụ trung gian thanh toán hoặc ví điện tử không (Nghị định 52/2024/NĐ-CP
      về thanh toán không dùng tiền mặt), hay phải giới hạn V-Coin là "điểm" không đổi ngược ra tiền;
    - xuất hóa đơn lúc nạp hay lúc dùng V-Coin; thuế của tiền bán app và tiền dự án trả cho lập
      trình viên;
    - nghĩa vụ phòng chống rửa tiền: giới hạn nạp, rút (hiện 10–50.000 V-Coin mỗi lần nạp, rút từ
      10 V-Coin, từ 10.000.000 ₫ cần hai người duyệt), định danh khách hàng (KYC).

    Trong lúc chờ, đặt `FECO_WALLET_WITHDRAWALS=false` để tắt việc tạo lệnh rút mới.
86. **Chi hộ qua cổng thanh toán.** Rút về ví MoMo hoặc ZaloPay của người dùng (không phải hoàn về
    giao dịch nạp) cần hợp đồng dịch vụ chi hộ với cổng. Hiện cách "chuyển khoản ngân hàng" do bộ
    phận Tài chính tự chuyển rồi ghi mã chuyển khoản. Có ký hợp đồng chi hộ với MoMo hoặc ZaloPay
    không?
87. **Hợp đồng dự án.** Hợp đồng hiện là thỏa thuận điện tử có lưu vết: nội dung, SHA-256, người ký
    (đánh dấu đồng ý và nhập họ tên), thời điểm ký. Cần luật sư xác nhận hai việc:
    - giá trị pháp lý theo Luật Giao dịch điện tử 2023, và doanh nghiệp có cần chữ ký số có chứng
      thư (CA) không;
    - rà soát mẫu hợp đồng: phạm vi, nghiệm thu, sở hữu mã nguồn, tranh chấp.
88. **Ví của tổ chức.** Ví V-Coin gắn với từng tài khoản người dùng. Tiền bán app của một công ty vào
    ví của chủ (owner) tài khoản nhà phát triển. Có cần ví riêng cho tổ chức, nhiều người cùng quản lý
    và phân quyền chi tiêu không?
89. **Logo VietLauncher dựa trên nhận diện FPT.** Theo yêu cầu, logo VietLauncher là chữ F nghiêng ghép
    từ ba thanh cam, xanh lá, xanh dương, lấy cảm hứng từ bộ ba màu của Tập đoàn FPT. Logo không
    chép hình hay chữ của logo FPT. Dùng yếu tố nhận diện của FPT trong sản phẩm cần bộ phận thương
    hiệu của FPT đồng ý trước khi phát hành thương mại. Ai sẽ xin ý kiến này?
90. **Phí nền tảng.** Phí bán app và phí dự án đã làm xong nhưng đang đặt 0%. Chủ dự án muốn mức
    phí nào khi ra mắt, và phí có tính trên tiền chia khi xử lý tranh chấp không (hiện có)?

## Thay đổi launcher-sidebar-and-web-apps (bản 1.7.0)

91. **Giấy phép ThesisAI.** Hai repo thesisai-fe và thesisai-be chưa có tệp LICENSE. Chủ dự án xác
    nhận tác giả đồng ý cho V-Eco tích hợp, sửa phần đăng nhập và dùng logo. **Cập nhật 09/12/2026**:
    thesisai-fe đã có LICENSE Apache-2.0 (commit `a5ffaea`); thesisai-be vẫn chưa có. Đề nghị tác giả:
    - thêm LICENSE vào hai repo, ví dụ MIT;
    - xác nhận bằng văn bản (email hoặc issue trên GitHub) để lưu hồ sơ.
92. **Chạy ThesisAI thật.** Bản vá ThesisAI mới được kiểm bằng `py_compile` và áp thử, chưa chạy
    thật. Muốn chạy trên máy dev cần tải về:
    - Ollama và mô hình `qwen2.5:7b`, `bge-m3` (khoảng 6 GB);
    - pgvector cho PostgreSQL;
    - thư viện Python (khoảng 1,5 GB) và npm (khoảng 400 MB).

    Chủ dự án cho phép tải phần nào, hay tác giả ThesisAI tự chạy và báo kết quả? Câu hỏi thứ hai
    là ThesisAI sẽ chạy ở đâu khi ra mắt, để đổi `web_url` sang HTTPS.
93. **App web qua Cổng nhà phát triển.** Hiện app web được đưa vào bằng `veco-tuf` và
    `veco-catalog` (nhà vận hành). Có cần cho nhà phát triển tự gửi app web qua Cổng nhà phát
    triển không? Nếu có, kiểm duyệt app web cần gì (kiểm tên miền, chính sách quyền riêng tư)?

## Thay đổi role-at-registration (bản 1.8.0)

94. **Xác minh trước khi duyệt vai trò.** Trang Phân quyền ghi email đã xác minh hay chưa, nhưng
    vẫn cho duyệt yêu cầu của email chưa xác minh. Có nên chặn duyệt cho tới khi email được xác
    minh không? Có cần kiểm mã số thuế với cơ quan thuế (tra cứu mã số thuế doanh nghiệp) trước khi
    duyệt Khách hàng doanh nghiệp và Công ty phát triển phần mềm không?

## Thay đổi production-readiness (bản 1.9.0)

95. **Cảnh báo refresh token bị dùng lại (task 2.5).** Launcher đổi refresh token trực tiếp với
    Hydra, nên V-Eco không biết khi nào Hydra phát hiện token bị dùng lại. Cần một trong hai:
    - Hydra phát sự kiện (bản Ory Network có event stream);
    - hoặc đưa việc đổi token qua veco-server.

    Chọn cách nào?
96. **API công khai của Kratos ở production.** Giới hạn đăng nhập sai, thử thách chống bot và
    trang "đã gửi email" giống nhau chỉ nằm trong veco-server. Gọi thẳng `/self-service/*/api` của
    Kratos thì bỏ qua được các lớp này. Khi dựng hạ tầng production (task 1.4), reverse proxy chỉ
    được mở các đường `/self-service/*/browser` và các trang chuyển hướng của Kratos. Bộ đếm đăng
    nhập sai cũng nên chuyển sang Valkey khi chạy nhiều máy chủ.
97. **Gói của app có giá và app riêng tư.** Mã khởi chạy đã chỉ cấp cho người được dùng app. Nhưng
    kho TUF vẫn phục vụ gói của mọi app cho bất kỳ ai, kể cả app có giá và bản build riêng của khách
    hàng. Có cần phục vụ các gói này qua đường có xác thực, hoặc mã hóa theo quyền dùng không?
98. **Lệnh hoàn chưa rõ kết quả.** Khi cổng không trả lời hoặc chữ ký phản hồi sai, lệnh hoàn giữ
    trạng thái "đang xử lý" và quản trị viên nhận cảnh báo đối chiếu. Hiện chưa có nút "đánh dấu
    thất bại, trả V-Coin" trên trang quản trị. Lệnh hoàn VNPAY trả mã 94 cũng chưa được hỏi lại kết
    quả. Có cần thêm thao tác này cho Tài chính không?
99. **Quỹ nền tảng.** Cấp V-Coin từ quỹ nền tảng là phát hành thêm V-Coin không có tiền thật đối
    ứng. Cần kế toán xác nhận cách hạch toán (chi phí khuyến mại) và có đặt hạn mức cấp mỗi tháng
    không.
100. **Đăng xuất từ app con.** Bấm đăng xuất trong một app dùng đăng nhập V-Eco chỉ kết thúc phiên
     của app đó; phiên V-Eco trên trình duyệt vẫn còn, nên lần đăng nhập OIDC sau không hỏi mật
     khẩu. Trên máy dùng chung, có nên hỏi "Đăng xuất cả V-Eco?" và kết thúc luôn phiên V-Eco không?

## Thay đổi mobile-launcher (bản 1.10.0)

101. **Phát hành trên Google Play.** APK hiện ký bằng khóa debug, chỉ để cài thử. Đưa lên Google
     Play cần:
     - tài khoản Google Play Console (phí một lần 25 USD) của V-Eco;
     - khóa tải lên lưu trong kho bí mật (GitHub Secrets);
     - chính sách quyền riêng tư và mục "An toàn dữ liệu" trên Play.

     Ai tạo tài khoản và giữ khóa?
102. **Phát hành trên App Store.** Bản iOS hiện chỉ chạy trên Simulator. Cài lên iPhone, TestFlight
     hoặc App Store cần tài khoản Apple Developer (99 USD/năm), chứng thư phân phối và provisioning
     profile cho `vn.feco.launcher`. Mua app bằng V-Coin trong app iOS có thể bị xem là mua hàng số
     phải qua In-App Purchase (Điều 3.1.1 của App Review Guidelines). Cần xem xét trước khi gửi duyệt:
     ẩn nút mua trên iOS, hoặc chỉ mở trang web.
103. **App di động thật trong danh mục.** Hiện Store chỉ có app desktop và app web. Có cần thêm nền
     tảng `android`, `ios` để nhà phát triển đăng app di động (mở trang Google Play hoặc App Store
     từ VietLauncher di động) không?

## Thay đổi mentor-integration (bản 1.11.0)

104. **Giấy phép của Mentor.** Repo Mentor chưa có tệp LICENSE. Chủ dự án xác nhận tác giả cho phép V-Eco
     tải, dựng, sửa phần đăng nhập và dùng logo, có ghi nguồn. Tác giả có thể thêm LICENSE (ví dụ MIT
     hoặc Apache-2.0) vào repo để Store ghi đúng giấy phép không?
105. **Khóa FPT AI của Mentor.** Hỏi đáp, soạn khóa học và nghiên cứu của Mentor gọi FPT AI Factory
     (`FPT_API_KEY`). V-Eco không giữ khóa này: người chạy gateway Mentor tự điền. Khi Mentor chạy cho
     nhiều người dùng V-Eco, ai trả chi phí AI? Có tính vào V-Coin không?
106. **Vai trò giáo viên.** Đăng nhập bằng V-Eco chỉ tạo tài khoản học sinh. Có nên dựa vào vai trò V-Eco
     (ví dụ một vai trò "giáo viên" được quản trị V-Eco duyệt) để tự cấp vai trò giáo viên trong Mentor
     không? Hiện quản trị Mentor nâng vai trò bằng `set-role`.
107. **Gateway Mentor dùng chung.** App desktop và web hiện gọi gateway ở `http://localhost:8100`, nên
     gateway phải chạy trên cùng máy. Có cần máy chủ Mentor chung (HTTPS) cho người dùng V-Eco không?
     Nếu có thì đặt ở đâu, và ai vận hành?
108. **Ký số app desktop Mentor.** `Mentor.exe` chưa ký số, nên Windows SmartScreen có thể cảnh báo.
     Gói vẫn được xác minh bằng chữ ký TUF của V-Eco. Có cần chứng thư ký mã cho app bên thứ ba
     không?

## Thay đổi chat-and-source-scan (bản 1.12.0)

109. **Lỗ hổng nghiêm trọng của thư viện.** OSV xếp CRITICAL thì bộ quét vẫn chỉ ghi mức `high`
     (chuyển duyệt tay, không tự từ chối), vì app có thể không dùng tới đoạn mã lỗi. Quét ThesisAI
     (frontend, commit `8f3735e`) thấy Next.js 16.4.0 có hai lỗ hổng chạy mã từ xa không cần đăng nhập
     (GHSA-2464-fhr4-w9xw, GHSA-673q-mjm6-r5xr). **Đã xử lý (21/11/2026)**: `thesisai-fe.patch` nâng
     Next.js lên 16.4.6; quét lại không còn lỗ hổng Next.js (`integrations/thesisai/SCAN.md`). Còn mở:
     có nên tự từ chối khi OSV ghi CRITICAL không? Và ai báo tác giả ThesisAI áp bản vá mới?
     **Cập nhật 09/12/2026** (thay đổi osv-critical-severity): lỗ hổng OSV CRITICAL nay là phát hiện
     `critical`, nên CI `integration-scan` thất bại khi chưa được cho phép. Duyệt app vẫn chỉ chuyển
     duyệt tay, không tự từ chối, theo design S1. Upstream thesisai-fe đã tự nâng Next.js lên 16.4.6
     (commit `5744687`); V-Eco ghim `5ef6f33`. Còn mở: duyệt app có nên tự từ chối không.
110. **Repo mã nguồn không tải được.** Repo riêng tư hoặc commit không tồn tại (GitHub trả 404) hiện bị
     từ chối với `source_scan`. Có nên chuyển duyệt tay thay vì từ chối không?
111. **Thư viện chỉ dùng khi phát triển.** Lỗ hổng trong thư viện dev (test, công cụ dựng) hiện cũng
     chuyển duyệt tay. Có nên bỏ qua nhóm này không?
112. **`[source]` và liên kết mã nguồn công khai.** Mã nguồn khai bằng `[source]` chỉ dùng cho kiểm
     duyệt. Có nên hiện nó thành liên kết "Mã nguồn" trên trang app không?
113. **Tắt nhóm "Tin nhắn".** Hiện tắt nhóm chỉ dừng email; thông báo trong trung tâm thông báo vẫn có,
     giống các nhóm tùy chọn khác. Có nên dừng cả thông báo trong app không?
114. **Chủ app trong Store.** Nút "Nhắn nhà phát triển" chỉ hiện khi app thuộc một tài khoản nhà phát
     triển có chủ đang hoạt động. App đưa vào bằng `scripts/dev-apps.sh` (như Mentor) không có tài khoản
     nhà phát triển nên không có nút. Có nên cho quản trị gán người nhận tin cho các app này không?
115. **Hỗ trợ xem tệp đính kèm.** Quản trị Hỗ trợ xem hội thoại bị báo cáo ở chế độ chỉ đọc, nhưng
     không tải được tệp đính kèm. Có cần cho tải (tệp đã quét sạch) để xử lý báo cáo không?
116. **Nhiều máy chủ.** "Không báo khi đang mở hội thoại" chỉ đếm kết nối trên từng máy chủ. Khi chạy
     nhiều máy chủ, người đang xem trên máy chủ khác vẫn có thể nhận thông báo. Có cần lưu người đang
     xem vào cơ sở dữ liệu không?
117. **Thu hồi rồi dùng lại refresh token.** App tự gọi `/oauth2/revoke` của Hydra rồi lại gửi chính
     refresh token đó tới V-Eco sẽ làm người dùng nhận cảnh báo "có dấu hiệu bị sao chép" nhầm. App
     chuẩn không làm vậy, và VietLauncher chỉ thu hồi khi đăng xuất. Có cần chuyển cả `/oauth2/revoke`
     qua V-Eco để tránh trường hợp này không?
118. **Chặn gọi thẳng điểm nhận token của Hydra.** Khi triển khai thật, có nên để proxy phía trước chỉ
     mở `/oauth2/token` của V-Eco, không mở `/oauth2/token` của Hydra ra Internet không? Hiện gọi thẳng
     Hydra vẫn chạy; V-Eco vẫn cảnh báo khi chủ token gửi token đã bị dùng lén lên V-Eco, nhưng không
     thấy được lần dùng lén đó.
119. **Đăng nhập Google/GitHub khi đang đăng nhập vào app con.** Khi người dùng bấm "Đăng nhập bằng
     Google" ở màn hình đăng nhập của một app con (luồng Hydra), V-Eco vẫn ghi nhật ký và kiểm tra
     thiết bị mới. Có cần hiện lại màn hình đồng ý của app ngay sau lần liên kết tài khoản đầu tiên không?
120. **Kratos trong CI dùng cơ sở dữ liệu bộ nhớ.** Hai lần CI gặp lỗi 500 "Could not update flow" của
     Kratos (`DSN=memory`) khi nhiều test chạy cùng lúc; chạy lại thì qua. Có nên chuyển Kratos của CI
     sang SQLite trên đĩa hoặc PostgreSQL không?
     **Đã quyết định (27/12/2026):** dùng PostgreSQL có sẵn của CI, CSDL riêng `kratos`
     (`infra/docker-compose.e2e.yml`).
121. **Thông báo của hệ điều hành và thông báo đẩy.** VietLauncher máy tính báo bản mới bằng hộp thoại,
     huy hiệu và trung tâm thông báo, chưa có thông báo của Windows/macOS. Điện thoại chỉ biết khi
     mở app hoặc quay lại từ nền, chưa có thông báo đẩy. Cả hai cần thư viện mới (ví dụ `notify-rust`;
     Firebase Cloud Messaging/APNs với khóa dịch vụ). Có cần không, và dùng dịch vụ đẩy nào?
122. **Một tài khoản, nhiều máy.** Máy chủ ghi "đã cài" theo tài khoản, không theo máy. Gỡ app ở một
     máy thì app rời "Ứng dụng của tôi" dù máy kia vẫn cài; máy kia báo lại khi cập nhật lần tới. Có
     cần ghi theo từng thiết bị không?
123. **Kênh beta.** VietLauncher chưa có lựa chọn nhận bản beta, nên bản beta không có thông báo và không
     hiện "Có bản mới". Có cần lựa chọn này (và thông báo cho người chọn beta) không?
124. **Phiên bản theo nền tảng.** Thông báo cập nhật gửi theo phiên bản, không theo nền tảng: bản 1.2.0
     chỉ có gói Windows vẫn báo cho người cài trên macOS. Máy chủ chưa biết người dùng cài trên nền
     tảng nào. Có cần ghi nền tảng khi VietLauncher báo đã cài không?
125. **Danh sách quản trị rất dài.** Bộ lọc chạy trên các dòng đã đọc: đơn 500 mới nhất, dự án 200,
     báo cáo tin nhắn 500. Khi vượt mức này, cần phân trang và lọc ngay trong cơ sở dữ liệu. Khi nào
     cần (ước lượng số đơn và dự án mỗi tháng)?
126. **Tìm người dùng theo một phần email.** Trang "Hỗ trợ người dùng" chỉ tìm theo đúng email hoặc
     mã đơn và che email, để nhân viên hỗ trợ không duyệt được danh sách người dùng. Có cần tìm theo
     một phần email hay tên (kèm ghi nhật ký) không?
127. **Bảng quản trị gốc trên máy tính và điện thoại.** Theo lựa chọn ngày 21/11/2026, VietLauncher và
     app di động mở trang web quản trị. Nếu sau này cần màn hình gốc (xem danh sách không cần trình
     duyệt), phải thêm API quản trị riêng có passkey. Có kế hoạch không?
128. **Tên miền gửi email khi ra mắt.** Máy dev dùng được Gmail với mật khẩu ứng dụng (khoảng 500
     email mỗi ngày). Khi ra mắt cần tên miền gửi riêng có SPF, DKIM, DMARC, và một dịch vụ gửi
     (ví dụ Amazon SES, Mailgun, Postmark) (task 14.3). Chọn dịch vụ nào, tên miền nào?
129. **Liên kết xác minh trên điện thoại.** Liên kết trong email xác minh trỏ về địa chỉ công khai
     của Kratos (`127.0.0.1` trên máy dev), nên mở trên điện thoại không được. Có nên đổi xác minh
     sang mã 6 số (như khôi phục mật khẩu) để nhập được từ bất kỳ thiết bị nào không?
130. **Đề nghị tác giả app con nâng thư viện.** Mentor còn `soupsieve` 2.10 cho Python dưới 3.11.5
     (nên nâng `requires-python`); ThesisAI upstream vẫn dùng Next.js 16.4.0 (bản vá của V-Eco nâng
     lên 16.4.6) và `zod` 3 qua `shadcn`. Ai liên hệ tác giả, và có cần V-Eco gửi pull request?
     **Cập nhật 09/12/2026**: ThesisAI upstream đã nâng Next.js lên 16.4.6 và bỏ `shadcn`; còn
     `cross-spawn` (mục 142).
131. **Gửi email thật khi chạy test.** E2E đọc email trong Mailpit. Khi Kratos dev gửi qua Gmail
     (`.dev/smtp-url`), chạy E2E sẽ gửi thư thật tới địa chỉ thử `@example.com` (đã xảy ra một lần
     ngày 23/11/2026). README nhắc khởi động lại Kratos với Mailpit trước khi test. Có cần chặn hẳn
     (E2E kiểm Kratos đang gửi tới Mailpit, không thì dừng) không?
132. **Phát hành VietLauncher qua kho phân phối.** `release.yml` dựng gói VietLauncher nhưng chưa ký vào kho
     TUF production (chưa có kho production, task 1.4 và 5.1). Khi có, bước ký gói `feco-launcher`
     nên chạy tự động trong `release.yml` hay do người giữ khóa targets làm tay?
133. **Giấy phép BinhAI Office.** Repo https://github.com/binhtran89/Demo_CraftAnything chưa có tệp
     giấy phép; V-Eco tích hợp theo xác nhận rằng tác giả cho phép (23/11/2026). Có văn bản cho phép
     của tác giả không, và nên đề nghị tác giả thêm giấy phép nào (ví dụ MIT)?
134. **Nơi chạy BinhAI Office khi ra mắt.** App là trang tĩnh; máy dev phục vụ ở
     `http://localhost:5180/`. Khi ra mắt, V-Eco có tự phục vụ bản dựng (CDN của V-Eco) không, hay
     tác giả tự đặt ở đâu đó? Cần đổi `web_url` sang HTTPS.
135. **Việc còn lại ở repo VPdf.**
     - Điền `reviewer` và `date` cho tám ngoại lệ trong `third_party/license-exceptions.toml`, theo
       lần duyệt ngày 23/11/2026, để `vpdf-license-check` qua.
     - Nâng `url` lên 2.5.9 (RUSTSEC-2026-0592).
     - Có làm bản macOS (đang tạm hoãn) để VietLauncher trên macOS cài được không?
136. **VPdf thoát ngay khi mở tệp (chưa tái hiện).** Lúc thử gói VPdf trên máy dev (23/11/2026),
     vài lần đầu `vpdf-app.exe` có tệp PDF đi kèm thì thoát với mã 0, không có thông báo, kể cả
     chế độ `--self-test`. Sau đó không tái hiện được với cùng tệp và cùng gói: bản release, bản
     debug, và khi chuyển tệp sang cửa sổ đang mở đều chạy bình thường. Nghi do cơ chế một phiên
     bản (`instance.json`) khi có cửa sổ VPdf khác đang mở. Nếu người dùng gặp lại, cần nhật ký từ
     VPdf (bản release không có console) để tìm nguyên nhân.
137. **Mentor 0.2.4 chưa đăng nhập bằng V-Eco.** Gói desktop tự chứa 0.2.4 (tích hợp 25/11/2026)
     dùng tài khoản Mentor tạo trên máy; hai bản vá "Đăng nhập bằng V-Eco" của V-Eco không áp được
     vì tác giả đã viết lại giao diện và gateway. Bản web vẫn là 0.2.2 có vá.
     - Có đề nghị tác giả Mentor đưa đăng nhập V-Eco (OIDC) vào mã gốc, hay V-Eco viết lại bản vá cho 0.2.4?
     - Gói chưa ký Authenticode (`Mentor.exe`, `gateway\mentor-gateway.exe`): kiểm duyệt thật sẽ từ chối.
     - Repo Mentor chưa có tệp LICENSE; `f-app.toml` của tác giả ghi `license = "TODO"`.
     - Gợi ý tác giả nâng `url` 2.5.9 và `cookie` 0.18.3 trong `apps/app/src-tauri/Cargo.lock`.
     - Gợi ý tác giả sửa test "adds a deadline by text" (`apps/app/src/research.test.tsx`). Test gõ
       hạn "25/11" không có năm nên hỏng từ 26/11/2026, ở cả 0.2.2 và 0.2.4. V-Eco tạm cố định ngày
       trong `mentor-app.patch` (1.22.0).
     - Gói tải khóa học từ Google Drive của chủ dự án Mentor và gọi nhà cung cấp AI bằng khóa người
       dùng nhập: cần chính sách quyền riêng tư thật (`privacy_policy` đang là chỗ giữ chỗ).
138. **VietLauncher trên Linux chưa thử với phiên đăng nhập thật.** CI kiểm lưu, đọc, xóa token qua
     GNOME Keyring không giao diện và thông báo khi không có D-Bus. Chưa thử đăng nhập trọn luồng
     trên máy Linux có màn hình (KDE KWallet, KeePassXC), vì máy dev là Windows.
139. **VietBuilder có theo cài đặt cá nhân của VietLauncher không?** Từ 1.22.0, VietBuilder dùng bảng màu
     sáng/tối, bo góc Trang nhã và phông hệ thống như VietLauncher (thay đổi `f-builder-feco-look`),
     với màu nhấn cố định là màu V-Eco `#0f6b5c`.
     - VietLauncher cho chọn chủ đề "Theo hệ thống", màu nhấn (Xanh dương, Xanh lục lam…) và tám
       phong cách họa sĩ. VietBuilder có nên đọc các lựa chọn này (ví dụ khi được mở từ launcher), hay
       giữ cài đặt riêng như hiện nay?
     - Màu nhấn Xanh lục lam của launcher (`#0d9488`) với chữ trắng chỉ đạt tương phản 3,7:1, dưới
       mức AA 4,5:1, nên VietBuilder giữ `#0f6b5c` cho nút có chữ.
140. **Một quản trị viên Tài chính tự kết thúc lệnh hoàn chưa rõ kết quả.** Từ 1.23.0, khi cổng không
     trả lời lúc gửi lệnh hoàn, một quản trị viên Tài chính ghi "Cổng đã hoàn" hoặc "Cổng không hoàn"
     (thay đổi `fcoin-payments-hardening`, D3). "Cổng không hoàn" trả V-Coin về ví người dùng.
     - Có cần người thứ hai xác nhận (như lệnh rút lớn) khi số tiền từ 10.000.000 ₫ không?
     - Quy trình đối chiếu với cổng (ai xem trang merchant, lưu bằng chứng ở đâu) cần chủ dự án quyết.
141. **Trạng thái lệnh hoàn của VNPAY và MoMo chưa thử với cổng thật.** Lệnh hoàn VNPAY trả mã 94
     (đang xử lý) hoặc lỗi mạng đều giữ "Đang xử lý" chờ Tài chính đối chiếu. Truy vấn trạng thái
     hoàn tự động mới thử với cổng giả của ZaloPay; cần khóa sandbox (xem mục 65) để thử VNPAY
     querydr cho lệnh hoàn và truy vấn hoàn của MoMo.

## Thay đổi osv-critical-severity (09/12/2026)

142. **`cross-spawn` 7.0.6 trong ThesisAI và BinhAI Office.** OSV công bố ngày 01/12/2026 lỗ hổng
     CRITICAL GHSA-ghv9-86vm-4v8m (chèn lệnh trên Windows khi gọi tệp `.bat`/`.cmd`), kèm hai lỗ hổng
     HIGH (GHSA-m6qr-m48x-3xhh, GHSA-w3gc-668g-rf8f); bản sửa là 7.1.0. Thư viện nằm trong
     `package-lock.json` của thesisai-fe (`5ef6f33`, qua `eslint`, chỉ dùng khi phát triển) và của
     BinhAI Office (`app/apps/web`, qua `cross-env` của `@react-three/drei`, không có trong bản dựng
     tĩnh). Chủ dự án cho phép ngày 09/12/2026: `scan-allow.toml` của hai app cho phép đúng mã
     GHSA-ghv9-86vm-4v8m để CI `integration-scan` không đỏ. Cần đề nghị hai tác giả nâng `cross-spawn`
     lên 7.1.0 trong lockfile (ví dụ `npm update cross-spawn`), rồi V-Eco ghim commit mới và bỏ hai mục
     cho phép. V-Eco không sửa repo của tác giả. Ai liên hệ tác giả?
     Cập nhật 17/12/2026: BinhAI Office vẫn chưa có commit mới sau `86a1fa3`; theo yêu cầu của chủ dự án,
     `scan-allow.toml` của BinhAI Office cho phép thêm hai mã HIGH, cùng lý do (bản dựng không chứa
     `cross-spawn`). Khi tác giả nâng thư viện, bỏ cả ba mục.

## Thay đổi remove-store-apps (09/12/2026)

143. **Câu hỏi về ThesisAI hết hiệu lực.** Chủ dự án gỡ ThesisAI (frontend và backend), Ghi chú, Bấm
     giờ, kibi, bottom và eframe template khỏi kho ngày 09/12/2026. Mục 91, 92, phần ThesisAI của mục
     109, 130 và phần thesisai-fe của mục 142 không còn cần trả lời. Mục 142 còn phần BinhAI Office.
144. **Gỡ app trên máy chủ thật.** Việc gỡ mới làm trên kho dev (`veco-tuf remove`, `veco-catalog
     remove`), không thu hồi nên bản đã cài vẫn mở được. Khi đã có máy chủ thật, có cần báo người đang
     cài (thông báo, email), hay thu hồi hẳn (`revoke`) để app không mở được nữa?

## Thay đổi hide-fcoin (10/12/2026)

145. **Trang quản trị Ví V-Coin khi ẩn.** V-Coin bị ẩn với người dùng, nhưng trang `/admin/wallet` vẫn mở
     cho quản trị viên Tài chính để xử lý nốt lệnh rút, lệnh hoàn và cấp V-Coin đang chờ. Có cần ẩn cả
     trang này (và mục Ví V-Coin trong bảng quản trị) không?
     **Đã trả lời (15/12/2026):** chủ dự án yêu cầu ẩn; thay đổi `hide-fcoin-admin`.
146. **Giá trong thương lượng dự án.** Khi ẩn V-Coin, đề nghị giá và giá thống nhất của dự án vẫn ghi theo
     V-Coin, vì đó là giá trị hợp đồng. Có cần đổi sang ghi theo đồng (₫) hoặc ẩn đơn vị không?
147. **Dự án đang làm dở.** Dự án đã ký quỹ trước khi ẩn vẫn bàn giao, nghiệm thu và trả V-Coin cho người
     nhận việc được, nhưng người nhận không rút V-Coin được cho đến khi bật lại. Có cần báo trước cho các
     bên không?

## Thay đổi vnd-prices-and-device-licenses (10/12/2026)

148. **Hóa đơn cho đơn mua app.** Hóa đơn điện tử hiện chỉ có mẫu cho dịch vụ xây app; đơn mua app trả bằng
     ₫ chưa xuất hóa đơn. Người bán trên hóa đơn là V-Eco hay nhà phát triển, và thuế suất bao nhiêu?
149. **Trả tiền cho nhà phát triển.** Tiền đơn mua app vào tài khoản cổng của V-Eco. Phí nền tảng bao nhiêu
     phần trăm, và trả cho nhà phát triển theo kỳ nào, bằng cách nào (chuyển khoản, đối soát hàng tháng)?
150. **Hoàn tiền đơn mua app.** Khi quản trị viên hoàn một đơn mua app, người mua có mất app (thu hồi
     quyền `license` và giấy phép cài) không? Hiện hoàn tiền không thu hồi gì, trừ trường hợp trả hai lần.
151. **Giới hạn của giấy phép theo máy.** Giấy phép ngăn bản cài chép sang máy khác mở bằng VietLauncher, và
     máy chủ không cấp mã đăng nhập V-Eco cho máy không có giấy phép, nên app con dùng V-SDK không chạy
     được. App không dùng đăng nhập V-Eco vẫn chạy được nếu mở thẳng tệp chương trình, và gói trong kho
     TUF vẫn tải được công khai. Có cần mã hóa gói hay bắt app con tự kiểm tra giấy phép (qua V-SDK) không?
     Người cố ý sửa `state.json` cũng có thể thay khóa kiểm tra; chỉ phần kiểm tra ở máy chủ là chắc chắn.
152. **Trạng thái cũ chép sang máy khác.** Thư mục dữ liệu của VietLauncher bản trước (chưa ghi mã máy) nếu
     bị chép sang máy khác thì ở lần đăng nhập đầu tiên được kích hoạt như bản cài của máy đó. Người dùng
     vẫn phải đăng nhập và có quyền dùng app, nên chấp nhận được; có cần chặn chặt hơn không?

## Thay đổi rename-to-v-eco (11/12/2026)

153. **Tên kho GitHub và tên miền.** Kho vẫn là `thanhlnt3/f-ecosystem-software`, ví dụ tên miền vẫn là
     `f-eco.example`, gói npm dự kiến `@f-eco`. Có đổi tên kho (GitHub chuyển hướng liên kết cũ) và tên miền,
     tên gói npm sang `v-eco` không? Đổi tên kho là việc của chủ kho trên GitHub.
154. **Biến môi trường và tên crate.** Theo phạm vi đã chọn, `FECO_*`, `F_BUILDER_*` và tên crate
     (`feco-server`, `f-builder-*`) giữ nguyên. Sau này có muốn đổi sang `VECO_*` không? Nếu đổi thì nên đọc
     cả tên cũ một thời gian để máy chủ đang chạy không hỏng cấu hình.
155. **Thư mục dữ liệu và kho khóa.** VietLauncher vẫn lưu ở `%LOCALAPPDATA%\F-Eco\Launcher` và kho khóa
     "F-Eco Launcher"; VietBuilder vẫn tạo dự án trong `Documents\F-Builder`. Có cần chuyển sang tên V- (chép
     dữ liệu cũ sang ở lần mở đầu tiên) không?
156. **Tên máy chủ MCP `f-builder`.** Tên này nằm trong cấu hình của các coding agent và trong tên công cụ
     (`mcp__f-builder__...`). Đổi sang `vietbuilder` sẽ cần dọn mục cũ trong cấu hình người dùng; có muốn đổi không?

## Thay đổi integration-proposals (12/12/2026)

157. **Chính sách giấy phép của đề xuất.** Đang chặn mã có GPL, AGPL, SSPL (theo danh sách giấy phép được
     phép của dự án) và cho phép giấy phép "Proprietary" (mã đóng của công ty). Có muốn cho phép LGPL (liên
     kết động) hoặc chặn cả mã đóng không?
158. **Chỉ có giao diện web.** Đề xuất gửi và duyệt trên web; chưa có API JSON, màn hình trong VietLauncher
     hay app di động. Có cần không?
159. **Quy tắc thương hiệu.** Tên app chứa V-Eco, V-Store, VietLauncher, VietBuilder, V-Coin (kể cả viết liền,
     có dấu cách) bị chặn với mọi tài khoản, kể cả tài khoản của chính V-Eco. Có cần danh sách tài khoản
     được miễn không?
160. **Lưu mã nguồn của đề xuất.** Zip tải lên được giữ ở nơi lưu tệp riêng tư, khóa `integrations/<id>/source.zip` (container `files` trên Blob khi triển khai, `FECO_PACKAGE_DIR/files/` ở máy dev; mã tải từ GitHub, GitLab bị xóa ngay sau khi quét)
     cả sau khi quyết định. Có cần tự xóa sau một thời gian (ví dụ 90 ngày sau khi từ chối) không?

## Rà soát bảo mật thanh toán (12/12/2026)

161. **Lệnh hoàn VNPAY "đang xử lý".** VNPAY trả `vnp_TransactionStatus` 05 (đang xử lý) hoặc 06 (đã gửi sang
     ngân hàng) cho hầu hết lệnh hoàn; V-Eco coi là đã hoàn (cộng vào số đã hoàn, gửi email, hủy V-Coin của lệnh
     rút) vì chưa truy vấn lại được trạng thái lệnh hoàn VNPAY. Nếu ngân hàng từ chối sau đó thì cần xử lý tay.
     Có cần truy vấn lại lệnh hoàn VNPAY (`querydr` với loại giao dịch hoàn) trước khi coi là xong không?
162. **Hạn mức hoàn tiền theo người duyệt.** Ngưỡng hai người duyệt (10.000.000 ₫) tính theo từng giao dịch. Một
     người Tài chính vẫn hoàn được nhiều giao dịch khác nhau (của nhiều khách) trong ngày, mỗi giao dịch dưới
     ngưỡng. Có cần hạn mức theo ngày cho mỗi người (như lệnh rút V-Coin) không? Nếu có thì mức bao nhiêu?
163. **Hoàn một phần đơn mua app.** Chỉ hoàn đủ tiền mới thu lại app; hoàn một phần (ví dụ bồi thường) thì người
     mua giữ app. Đúng ý không?
164. **Giới hạn số máy cài một app đã mua.** Mã máy do VietLauncher gửi, không giới hạn số máy; gỡ máy trên web thì
     cùng token launcher cài lại được ngay (design D4). Có cần giới hạn số máy, hoặc khóa máy đã gỡ trong một thời
     gian không?
165. **MoMo.** (a) `resultCode` 9000 (đã cấp quyền, chưa trừ tiền) đang được coi là đã thu; với `captureWallet`
     tự trừ tiền thì mã này không xuất hiện, nhưng nếu đổi sang thanh toán hai bước thì phải sửa. (b) Kết quả truy
     vấn giao dịch của MoMo chưa được kiểm chữ ký (chỉ dựa vào TLS). Có cần làm không?
166. **Bảng `payment_events`.** Callback sai chữ ký vẫn được lưu (để điều tra), nên ai cũng gửi được nhiều dòng
     rác, chỉ bị giới hạn bởi bộ giới hạn theo IP. Có cần giới hạn riêng hoặc tự xóa sự kiện sai chữ ký cũ không?

## Thay đổi replace-vpdf-with-vietpdf (14/12/2026)

167. **Câu hỏi về VPdf hết hiệu lực.** Chủ dự án đồng ý thay VPdf bằng VietPDF (Viện QACI) ngày
     14/12/2026: `integrations/vpdf/`, lệnh `dev-apps.sh vpdf` và job CI `vpdf` đã gỡ. Mục 135 và 136
     không còn cần trả lời. Máy dev đã cài VPdf vẫn mở được bản đã cài (gỡ khỏi kho, không thu hồi).
168. **Ký mã và nộp bản thật của VietPDF.** Gói VietPDF chưa ký Authenticode nên `v-dev publish` sẽ
     từ chối. V-Eco có chứng thư dùng chung cho app tích hợp không, hay Viện QACI tự lo? Ai tạo tài
     khoản nhà phát triển và app `vietpdf` trên máy chủ thật?
169. **Bản macOS của VietPDF.** Mã nguồn chạy được trên macOS nhưng chưa dựng và kiểm thử; gói hiện chỉ
     có Windows x64. Có cần bản macOS cho VietLauncher trên macOS ở đợt này không?

## Rà soát bảo mật VietPDF (14/12/2026)

170. **Giấy phép ngoài danh sách cho phép.** Tệp chạy VietPDF có `jpeg-encoder` (IJG), `webpki-roots`
     (CDLA-Permissive-2.0) và font mặc định của egui (Ubuntu-font-1.0). Cả ba là giấy phép dễ dãi
     nhưng chưa có trong danh sách của V-Eco. Thêm ba giấy phép này vào danh sách cho app tích hợp,
     hay yêu cầu VietPDF bỏ các thư viện đó? (`integrations/vietpdf/SCAN.md`)
     **Đã trả lời (14/12/2026):** chủ dự án cho phép cả ba; đã thêm vào `deny.toml` và
     `clients/f-builder/deny.toml`.
171. **JavaScript trong PDF bật mặc định.** VietPDF có sandbox và giới hạn script lúc mở, nhưng mô tả
     ban đầu nói "tắt mặc định". Có yêu cầu Viện QACI đổi mặc định thành tắt trước khi phát hành thật?
     **Viện QACI trả lời (16/12/2026):** app desktop tắt JavaScript/XFA khi khởi động từ commit `1ff78b7`
     (trước bản ghim đầu); `Session::js_off` của engine chỉ là mặc định cho CLI và test. VietPDF 0.2.1
     (`1c56d20`) thêm test cho đúng bước khởi động; xem `integrations/vietpdf/SCAN.md`.
172. **Dữ liệu ngoài `FECO_APP_DATA_DIR` và chữ "PdfCraft".** Nhật ký, từ điển, clipboard vẫn ghi vào
     `%LOCALAPPDATA%\PdfCraft`; giao diện tiếng Anh còn "PdfCraft" và nhắc "ArtCraft Launcher". Đề nghị
     Viện QACI sửa ở repo VietPDF rồi ghim commit mới.
     **Viện QACI trả lời (16/12/2026):** đã sửa ở VietPDF 0.2.1 (`1c56d20`): dữ liệu vào
     `FECO_APP_DATA_DIR`, giao diện mọi ngôn ngữ không còn "PdfCraft", "ArtCraft Launcher" thành
     VietLauncher, `OriginalFilename` là `VietPDF.exe`. Commit ghim trong `integrations/vietpdf/README.md`.

## Thay đổi hide-fcoin-admin (15/12/2026)

173. **Lệnh rút, lệnh cấp V-Coin đang chờ.** Khi ẩn V-Coin, trang quản trị Ví V-Coin cũng ẩn, nên
     lệnh rút và lệnh cấp V-Coin còn chờ (V-Coin đang bị giữ) không được duyệt hay từ chối cho đến khi
     bật lại `FECO_FCOIN=true`. Có cần bật lại tạm thời để xử lý hết, hoặc báo cho người dùng có lệnh
     đang chờ không?

## Thay đổi rename-to-vietlauncher-vietbuilder (15/12/2026)

174. **Tên còn sót ở máy đã cài và client OAuth.** Máy đã cài launcher bản cũ tự cập nhật lên bản mới vẫn giữ tên
     tệp `v-launcher.exe` (lối tắt trỏ vào đó); client OAuth đã đăng ký trong Hydra vẫn mang tên "V-Launcher"
     cho đến khi tạo lại. Có cần bản cập nhật tự đổi tên tệp và lối tắt, và cập nhật tên client trên máy chủ thật
     không?

## Thay đổi local-ai (15/12/2026)

175. **Máy chủ suy luận.** Muse Glimmer 30B cần GPU ≥ 24 GB. Máy chủ suy luận dự phòng cho web, di động và máy yếu
     đặt ở đâu (máy nào, GPU gì), và ai vận hành? Trước khi có, `FECO_AI_UPSTREAM` để trống thì API trả `ai_busy`.
176. **Muse Spark Open.** Mô hình 816B cần ≥ 700 GB VRAM và dùng Muse Model License (ghi "Built with Muse Spark
     Open", ngưỡng doanh thu 20 triệu USD, chính sách sử dụng). Có muốn duyệt giấy phép này và chuẩn bị phần cứng để
     dùng sau không?
177. **Hạn mức và chi phí.** AI miễn phí cho mọi người dùng đã đăng nhập hay có hạn mức theo gói? Mặc định đề xuất:
     20 yêu cầu mỗi phút, 2 yêu cầu đồng thời mỗi người dùng trên máy chủ; AI tại chỗ không giới hạn.
178. **Mô hình nhỏ.** Chọn mô hình nhỏ nào cho máy yếu và máy dev (Qwen3.5-9B hay Gemma 4 12B)? Sẽ kiểm giấy phép
     trên thẻ mô hình ở Hugging Face trước khi tải.
179. **Giấy phép trong runtime AI tại chỗ.** `llama-server` luôn liên kết miniaudio (Unlicense hoặc MIT-0),
     sheredom/subprocess.h (Unlicense), sha1 và sha256 (public domain), chưa có trong danh sách cho phép. Có đồng ý
     thêm ngoại lệ vào `third_party/license-exceptions.toml` để phát hành gói `veco-local-ai` không? Trước khi có,
     gói chỉ ở kho dev.
180. **Bản dựng GPU.** Máy dev có GPU 12 GB nhưng CUDA 11.2 quá cũ cho trình biên dịch hiện tại, nên runtime chỉ
     chạy CPU (khoảng 5 token/giây với Qwen3.5 9B). Có muốn cài CUDA mới hoặc Vulkan SDK để dựng bản GPU không
     (cần tải bộ công cụ, xin phép riêng)?

## Thay đổi ai-cloud-or-local (16/12/2026)

181. **Client OAuth Google.** Đăng nhập bằng Gmail cần một OAuth client (loại Web application) trong Google Cloud
     Console của V-Eco, redirect `http://127.0.0.1:4433/self-service/methods/oidc/callback/google` cho máy dev và địa
     chỉ Kratos thật cho máy chủ. Tôi không tạo tài khoản hay client thay chủ dự án: anh/chị tạo rồi lưu vào
     `.dev/google-oidc-client-id` và `.dev/google-oidc-client-secret`. Màn hình đồng ý của Google có cần xác minh
     (tên app, logo, chính sách) trước khi mở cho mọi người không?
182. **Chọn "trên máy" thì web và điện thoại không có AI.** Máy chủ không trả lời thay (`409 ai_local_only`). Có muốn
     thêm lựa chọn thứ ba "trên máy khi có, đám mây khi ở web/điện thoại" không?
183. **Remote cho repo VietAI.** `E:\F-Eco\VietAI` là git cục bộ, chưa có remote. Đặt ở đâu (ví dụ
     `Qaci-Vietsoft/VietAI`, riêng tư)? Mô hình và runtime không đưa vào git.
184. **Gói AI đã ký vẫn ở ổ C.** Tệp 5,7 GB `veco-local-ai-0.1.0` trong kho TUF dev (`.dev/tuf/repo/targets`) vẫn ở
     ổ C vì kho phục vụ mọi app. Có muốn chuyển cả kho TUF dev sang ổ E (đặt lại `FECO_TUF_REPO`) không?

## Tích hợp app VietSoft vào Cửa hàng (16/12/2026)

185. **VietBrowser chưa tích hợp.** Nhánh `main` của Qaci-Vietsoft/VietBrowser chỉ có README; bản phát hành thử chỉ
     có tệp chạy. V-Eco chỉ dựng app từ mã nguồn đã quét, nên chưa tích hợp. Khi nào nhóm VietBrowser đẩy mã nguồn?
     **Cập nhật 16/12/2026 (chủ dự án chọn chưa tích hợp):** mã nguồn đã có ở nhánh `chromium-fork-foundation`, tag
     `v0.1.0-dev.20261215` (commit `61f80fe`): fork Chromium 156.0.8078.149 gồm bản vá, mã C++ riêng, branding, script.
     - Quét ở commit đó (`.dev/scans/VietBrowser-61f80fea…/scan-report.md`): critical 10, high 33. Một critical là
       khóa `CRUX_API_KEY` công khai của Chromium nằm ở dòng bị **xóa** trong `fork/patches/0007-…`, không phải khóa
       của VietBrowser; chín critical và mọi high là Pillow 12.3.0 trong `fork/scripts/requirements-brand.txt`, chỉ
       dùng khi dựng branding, không vào trình duyệt. Quét chỉ gồm mã của VietBrowser, không gồm Chromium.
     - Không dựng được trên máy dev: cần Linux, Docker, khoảng 30 GB RAM, hơn 100 GB đĩa, khoảng 2 giờ trên 24 lõi.
     - Bản phát hành duy nhất là bộ cài `VietBrowser-0.1.0-dev-Setup-x64.exe` (163 MB, chưa ký số; SHA-256
       `1620cf7b…0581` khớp mã băm GitHub công bố, nhưng `HUONG-DAN-CAI-DAT.txt` ghi mã khác, `83F02DDC…D385`). Tác giả
       ghi đây là bản thử, không đưa cho người dùng thật. Bộ cài cài vào `%LOCALAPPDATA%\Chromium\Application`
       (chung với Chromium), nhà phát hành "The Chromium Authors", nên VietLauncher không quản lý được cài, cập nhật, gỡ.
     Có đề nghị nhóm VietBrowser phát hành gói ZIP chạy tại chỗ cho Windows (như VietMail), đổi thư mục cài và tên nhà
     phát hành, nâng Pillow ≥ 13.0.0 và sửa mã băm trong hướng dẫn cài không?
186. **Giấy phép VietWord, VietMeet, VietMail.** VietWord và VietMeet chưa có giấy phép (VietWord ghi "chưa quyết định,
     Q4"); VietMail ghi `Proprietary` trong `f-app.toml`. Theo QUESTIONS.md 157, mã của công ty được đưa vào đề xuất
     tích hợp, nên ba app này chỉ ở kho dev. Trước khi phát hành thật, chọn giấy phép nào cho từng app?
187. **VietCell và VietSlide chưa có tệp LICENSE.** Cả hai chỉ ghi `MIT OR Apache-2.0` trong `Cargo.toml`
     (VietSlide có LICENSE-MIT, LICENSE-APACHE trong `deckcraft-base/`). Có cần nhóm VietCell thêm LICENSE-MIT và
     LICENSE-APACHE ở gốc repo không?
188. **aws-lc-sys trong VietSlide.** Cây phụ thuộc của VietSlide có `aws-lc-sys` (qua rustls, sigstore), giấy phép
     gồm điều khoản OpenSSL, chưa có trong danh sách cho phép. Có đồng ý thêm ngoại lệ, hay đề nghị VietSlide dùng
     rustls với `ring`?
189. **Rust 1.100.1 cho VietCell.** VietCell khai `rust-version = "1.100"`; máy dev có Rust 1.99.1. Có cho phép tải
     bộ công cụ Rust 1.100.1 (rustup, bản chính thức) để dựng VietCell không? VietSlide và VietMail cũng ghim 1.100.1
     trong `rust-toolchain.toml` nhưng dựng được bằng stable.
     **Đã trả lời (16/12/2026):** chủ dự án cho phép tải Rust 1.100.1; VietCell đã dựng và ký vào kho dev.
190. **libwebrtc cho VietMeet.** Crate `livekit` tải thư viện libwebrtc dựng sẵn (của LiveKit, trên GitHub) khi dựng.
     Có cho phép tải bản dựng sẵn đó, hay cần tự dựng libwebrtc từ mã nguồn (rất lâu, cần depot_tools)? VietMeet còn
     cần máy chủ riêng (api-rs, PostgreSQL, LiveKit): có dựng máy chủ dev cho VietMeet không?
     **Đã trả lời một phần (16/12/2026):** chủ dự án cho phép tải libwebrtc dựng sẵn; VietMeet đã dựng nhưng chưa
     phát hành (câu 193). Máy chủ dev cho VietMeet vẫn chờ trả lời.
191. **Đăng nhập V-Eco cho các app.** Chỉ VietMail và VietCalendar đã đăng nhập bằng tài khoản V-Eco (`fsdk`).
     VietSlide, VietCell, VietWord, VietMeet, VietNotion chưa có; VietNotion đăng nhập bằng Google hoặc email trên
     bản web của nó. Có yêu cầu các nhóm thêm `fsdk` (đăng nhập, `fsdk::ai` cho AI) trước khi phát hành không?
192. **VietMail và VietCalendar cùng cổng 47280.** Cả hai dùng redirect `http://127.0.0.1:47280/callback`. Mở cùng lúc
     hai app khi chưa đăng nhập thì app thứ hai không nhận được callback. Có đề nghị VietMail đổi cổng không?
193. **FFmpeg LGPL trong libwebrtc của VietMeet.** Bản libwebrtc dựng sẵn của LiveKit (`webrtc-a6e4448`) bật H.264
     (`rtc_use_h264 = true`, `ffmpeg_branding = "Chrome"`), nên có FFmpeg của Chromium (LGPL-2.1+) liên kết tĩnh vào
     `VietMeet.exe`; `LICENSE.md` của libwebrtc kèm văn bản GPL/LGPL của FFmpeg. LGPL chưa có trong danh sách giấy
     phép được phép, nên VietMeet đã dựng nhưng chưa ký vào Cửa hàng dev. Chọn: (a) cho phép LGPL-2.1+ cho FFmpeg
     trong libwebrtc (liên kết tĩnh thì phải cho người dùng liên kết lại, ví dụ phát kèm tệp đối tượng), (b) tự dựng
     libwebrtc với `rtc_use_h264 = false` (cần depot_tools, rất lâu; mất H.264, còn VP8/VP9/AV1), hay (c) đề nghị
     nhóm VietMeet hoặc LiveKit cung cấp bản không có FFmpeg?
     **Đã trả lời (16/12/2026):** chọn (a). Ngoại lệ LGPL-2.1-or-later cho FFmpeg trong libwebrtc ghi ở
     `third_party/license-exceptions.toml`; VietMeet đã ký vào Cửa hàng dev.

## Thay đổi subapp-code-independence (16/12/2026)

194. **Nơi đặt bản vá Mentor.** Bản vá đăng nhập V-Eco của Mentor đã chuyển sang repo git cục bộ
     `E:\F-Eco\Mentor-VEco` (chưa có remote, như VietAI). Có muốn đưa lên GitHub (fork Mentor của chủ dự án với
     nhánh `feco-login`, hoặc repo riêng), hay đề nghị tác giả Mentor nhận bản vá để V-Eco chỉ ghim commit của
     Mentor? Khi chưa có remote, không còn CI nào kiểm bản vá còn áp được.
195. **Bản phát hành V-Eco không còn gói Mentor.** Từ bản kế tiếp, `mentor-*-windows-x64.zip` không đính kèm bản
     phát hành V-Eco; người dùng cài Mentor từ Cửa hàng. Có cần ghi chú riêng cho người dùng đã quen tải từ trang
     phát hành không?
196. **Ghi công thư viện trong gói VietMail.** ZIP phát hành VietMail v0.1.0 chỉ có ba tệp chạy và giấy phép
     phông OFL, không có danh sách giấy phép của các crate Rust liên kết tĩnh (MIT, Apache-2.0...). Có đề nghị nhóm
     VietMail đưa `THIRD_PARTY_NOTICES` vào ZIP từ bản sau không?

       mức AA 4,5:1, nên VietBuilder giữ `#0f6b5c` cho nút có chữ.
197. **Đổi tên hiển thị F- thành V- (quyết định của chủ dự án, 02/12/2026).** V-Eco → V-Eco,
     VietLauncher → VietLauncher, VietBuilder → VietBuilder, V-Coin → V-Coin, V-SDK → V-SDK,
     V-EcoSystem-Software → V-EcoSystem-Software; V-Store chỉ còn "Store". Đã đổi trong giao diện,
     bản dịch, tài liệu và chữ trong spec. Tên kỹ thuật giữ nguyên để không hỏng dữ liệu hay tích
     hợp: tiền tố `feco`/`FECO_*`, cookie `feco_*`, crate và binary `f-builder-*`, SDK `fsdk`,
     manifest `f-app.toml`, CLI `v-dev`, thư mục dữ liệu (`%LOCALAPPDATA%\F-Eco\Launcher`,
     `Documents\F-Builder`), khóa keychain `F-Eco Launcher`, gói cài MSI/DMG của VietBuilder (thư mục
     cài, khóa registry, tên `.app`), header `X-VietBuilder-Stand-In`, dấu `# F-BUILDER-DRAFT`,
     migration đã chạy, `NOTICE` gốc và các bản vá `.patch` cho repo bên ngoài.
     - Có đổi luôn tên cài đặt của VietBuilder (thư mục `Program Files\VietBuilder`, tên `.app`, tên
       hiển thị trong gói MSI/DMG) không? Cần một bản cài chuyển tiếp để không cài trùng hai bản.
     - Tên miền ví dụ (`f-eco.vn`, `f-eco.example`) giữ nguyên; tên miền thật của sản phẩm là gì?

198. **Giao diện web theo phản hồi người dùng (02/12/2026): ít màu kiểu cửa hàng ứng dụng, nhấn mạnh
     sản phẩm Việt Nam và an tâm bảo mật.** Đã đổi: bảng màu trung tính (nền `#F5F5F7`, thẻ trắng,
     viền 1px, một màu nhấn chàm của logo), phông Be Vietnam Pro (OFL-1.1, tự phục vụ ở `/fonts`,
     `assets/fonts/be-vietnam-pro`), cờ đỏ sao vàng và họa tiết vòng tròn kiểu mặt trống đồng (vẽ
     mới) làm điểm nhấn, trang chủ đưa bảng "kiểm tra trước mỗi lần cài" và phần bảo mật lên đầu,
     thêm phần "Phần mềm tự chủ của người Việt".
     - Người dùng muốn "để tiếng Việt". Hiện máy chủ đã mặc định tiếng Việt, nhưng spec
       (platform-support: "Trình duyệt tiếng Nhật", "Trình duyệt tiếng Pháp") bắt buộc tự chọn ngôn
       ngữ theo `Accept-Language`, nên trình duyệt tiếng Anh vẫn thấy tiếng Anh. Có bỏ việc tự nhận
       theo trình duyệt (luôn tiếng Việt cho tới khi người dùng chọn ngôn ngữ khác) không? Nếu có
       cần sửa spec và test E2E tương ứng.
     - Các câu "Do VietSoft phát triển tại Việt Nam", "Sản phẩm của VietSoft, đội ngũ người Việt"
       cần chủ dự án xác nhận là đúng sự thật trước khi phát hành. Có thêm câu về nơi lưu dữ liệu
       (ví dụ máy chủ đặt tại Việt Nam) không? Chưa thêm vì chưa có thông tin hạ tầng.

199. **Bộ logo 8 phần mềm VietSoft (02/12/2026, `assets/logos/apps/`, xem `docs/design/logos/index.html`).**
     Vẽ mới, cùng hệ với logo VietSoft (ô bo 112/512, màu riêng mỗi app, điểm nhấn vàng `#FBBF24`).
     - Tên "VietNotion" chứa nhãn hiệu Notion, trái quy định không dùng tên sản phẩm thương mại khác
       (AGENTS.md). Đổi thành tên nào (ví dụ VietNote, VietPage, VietSpace)? Logo khối hiện tại hợp
       với cả ba tên.
     - "VietWord" và "VietCell" dùng từ thông dụng, rủi ro thấp hơn nhưng nên tra cứu nhãn hiệu tại
       Cục Sở hữu trí tuệ trước khi đăng ký.

200. **8 phần mềm sắp ra mắt ở phần đầu trang chủ (lưới logo bên phải) (02/12/2026, `src/upcoming.rs`, `/upcoming/{slug}`).**
     Bản giao diện, danh sách cố định trong mã, logo lấy từ `docs/design/logos/bo-8-app-la-ban-nen-ngoc`
     (chép vào `assets/logos/upcoming/`, khác bộ `assets/logos/apps/` của mục 142).
     - Thứ tự ưu tiên đang tạm đặt (vòng trong cùng trước): VietWord, VietCell, VietSlide, VietPDF,
       VietMail, VietCalendar, VietNotion, VietBrowser. Chủ dự án xác nhận thứ tự.
     - ~~Mô tả và 3 tính năng dự kiến của từng sản phẩm là bản nháp~~: đã thay bằng dữ liệu Excel trong DB (mục 144).
     - Có cần nút "Báo cho tôi khi ra mắt" (cần lưu email, chưa có trong spec) không? Chưa làm.
     - ~~Khi có dữ liệu thật, danh sách nên chuyển sang Store~~: đã chuyển, `catalog_apps.status = 'upcoming'` (mục 144).

201. **Dữ liệu 8 phần mềm sắp ra mắt chuyển vào DB (03/12/2026, migration `0028_upcoming_apps.sql`, `veco-catalog add-upcoming`).**
     Nguồn: tệp "Vietsoft danh sach phan mem.xlsx" của nhóm sản phẩm, chuẩn hóa bằng
     `docs/design/du-lieu-8-app/build.py` thành `upcoming.json` (xem trước: `docs/design/du-lieu-8-app/index.html`).
     Thay cho 3 tính năng nháp của mục 143. Spec `app-catalog` thêm Requirement "Phần mềm sắp ra mắt".
     - Dòng 54 (VietBrowser, nhóm "Tích hợp Store"): "Đăng nhập bằng tài khoản gmail". Có phải ý là đăng
       nhập bằng tài khoản V-Eco? Đang giữ nguyên chữ trong Excel.
     - 50/99 tính năng chưa có mô tả; VietMail và VietCalendar gần như chưa có. VietWord, VietCell,
       VietSlide, VietPDF chưa chia nhóm tính năng. Nhóm sản phẩm bổ sung không?
     - Nội dung chỉ có tiếng Việt: trang tiếng Anh, Pháp, Nhật hiện chữ tiếng Việt (trước đây có tagline
       và 3 tính năng đã dịch). Cần bản dịch không, và lưu ở đâu (cột hoặc bảng theo ngôn ngữ)?
     - Nhà phát triển ghi "VietSoft"; client_id và license để trống tới khi phát hành. Chưa có lệnh
       chuyển "sắp ra mắt" sang "đã phát hành" (sẽ cần OAuth client, giấy phép và phiên bản đã duyệt).
       **Đã trả lời (17/12/2026, thay đổi launch-upcoming-app):** ra mắt cùng lần ký gói vào TUF bằng
       `veco-catalog tuf-enqueue publish ... --launch app.json` (cần `client_id`, `license`); khi ký
       xong, cùng giao dịch ghi phiên bản và chuyển sang đã phát hành. Không có lệnh ra mắt riêng.
     - Tên V-Eco/VietLauncher/V-Coin/V-SDK trong Excel đã đổi sang tên V- (mục 140).
     - Ảnh chụp màn hình (03/12/2026, migration 0029): trang chi tiết đã có khu ảnh, hiện chỗ dành
       sẵn khi chưa có ảnh. Cần nhóm sản phẩm gửi ảnh thật cho từng phần mềm (PNG/JPEG/WebP, tối đa
       8 ảnh, 2 MB, 4096 px) kèm chú thích ngắn; chú thích hiện chỉ có tiếng Việt.

## Thay đổi blob-storage-for-distribution

202. **SDK Azure cho Rust không xác thực được bằng khóa tài khoản (task 1.1, design Open Questions 1).**
     Kiểm `azure_storage_blob` 1.1.0 (bản ổn định, 08/09/2026, MIT) và 1.2.0-beta.1 (09/11/2026):
     - Có đủ thao tác cần: `stage_block`/`commit_block_list`, `if_match`/`if_none_match`,
       `start_copy_from_url`, `set_metadata`, `list_blobs`, tải về theo luồng.
     - Xác thực chỉ có Entra ID (`TokenCredential` của `azure_identity`) hoặc URL đã kèm SAS.
       Không có Shared Key, không đọc chuỗi kết nối; crate SAS (`azure_storage_sas`) chỉ tạo SAS
       ủy quyền người dùng, cũng cần Entra ID.
     - Crate cũ `azure_storage_blobs` 0.21 có khóa tài khoản nhưng đã ngừng (10/2024); không dùng.
     - Cần `rust-version` 1.88; workspace đang ghi 1.85 (Dockerfile build bằng 1.97).

     Theo design, chuyển sang **managed identity của máy ảo**: máy chủ dùng
     `ManagedIdentityCredential`, không cần chuỗi kết nối hay Docker secret. Cần chủ dự án:
     bật system-assigned identity cho máy ảo dev (và production), gán `Storage Blob Data Contributor`
     trên tài khoản lưu trữ (hoặc từng container `tuf`, `downloads`, `files`). Máy dev dùng
     `az login` (`DeveloperToolsCredential`); test dùng Azurite với `--oauth basic` qua HTTPS.
     `AZURE_STORAGE_CONNECTION_STRING` vẫn dùng cho các script `deploy/` (tạo SAS bằng `az`).

     **Đã quyết (04/12/2026):** chủ dự án chọn SAS ngắn hạn do `az` tạo thay cho managed identity:
     container `blob-sas` dùng chuỗi kết nối sẵn có, tạo SAS 3 giờ theo từng container mỗi 30 phút;
     máy chủ chỉ đọc SAS (design B6). Managed identity để sau.

203. **Ai tạo container `tuf` và `files` trên tài khoản lưu trữ thật (task 4.7, 6.1, design B6, B8)?**
     Design và tasks chỉ tạo ba container cho Azurite (`scripts/azurite.sh`); SAS từ `blob-sas`
     chỉ có quyền trong container nên máy chủ không tự tạo được. Trên tài khoản dev, chủ dự án đã
     tạo `tuf` và `files` (riêng tư) bằng tay ngày 04/12/2026. Đề xuất: thêm vào
     sổ tay cắt chuyển (task 6.2) bước `az storage container create -n <tên> --public-access off`
     cho `tuf` và `files` trước lệnh chuyển, chạy bằng chuỗi kết nối như `blob-sas`, hoặc để
     `blob-sas-refresh.sh` tạo container còn thiếu khi khởi động. Cần chủ dự án chọn.

## Thay đổi repo-linked-submission

204. **Token GitHub của máy chủ cho repo công khai (design Risks).** Không có token, API GitHub
     chỉ cho 60 yêu cầu mỗi giờ mỗi IP. Mỗi lần hỏi một liên kết tốn 2–3 yêu cầu, nên hỏi mỗi 15 phút
     chỉ đủ cho khoảng 8 liên kết công khai. Máy chủ đọc `FECO_GITHUB_TOKEN` (tùy chọn, token không
     cần quyền gì) cho repo công khai. Chủ dự án có tạo token này cho staging và production không?
205. **Azure DevOps không có release (design L5).** Hiện chọn: tag mới trên nhánh đích tạo phiên bản
     nháp và báo nhà phát triển tải tệp app lên. Có cần lấy tệp từ Azure Artifacts (Universal Packages)
     hoặc artifact của Azure Pipelines không?
206. **App desktop mới có được tạo mà không liên kết repo không?** Hiện vẫn được: form tạo app cũ và
     `v-dev publish` giữ nguyên, hộp thoại "Nộp app" là đường thứ hai.
207. **Quản trị có cần tải gói về xem trước khi phát hành không?** Hiện hàng "Chờ phát hành" chỉ hiện
     tóm tắt kiểm tra và báo cáo quét.
208. **`f-app.toml` cố định ở gốc repo.** Monorepo có cần chọn thư mục không?
209. **Tạo lại đúng tag cũ sau khi quay lại (spec admin-console "Bản mới sau khi quay lại").** Mỗi
     tag chỉ xử lý một lần (`repo_links.processed_tags`), nên xóa rồi tạo lại tag `v1.3.0` (kể cả ở
     commit khác) bị bỏ qua và nhà phát triển không được báo. Tag mới có tên khác cùng phiên bản (ví
     dụ `1.3.0`, hay `v1.3.0-hotfix` mà manifest vẫn ghi 1.3.0) thì được báo "phiên bản phải lớn hơn
     1.3.0" như spec; E2E kiểm theo cách này. Có cần nhớ cả commit của tag để báo khi tag bị tạo lại
     không?
210. **Trang app trong bảng quản trị (`/admin/apps/{app}`).** Spec chỉ nói "trang app trong bảng
     quản trị" nhưng trước đây chưa có trang này. Hiện người duyệt mở nó từ tên app ở hàng "Chờ phát
     hành" và từ đường dẫn trong cảnh báo `rollback`; chưa có ô tìm app. Có cần danh sách hay ô tìm
     mọi app trong mục Kiểm duyệt không?
211. **Nút "Kiểm tra repo ngay" (đã quyết).** Chủ dự án yêu cầu ngày 08/12/2026 một nút hỏi repo ngay,
     chỉ cho quản trị. Hiện đặt ở trang app quản trị `/admin/apps/{app}`, dùng được với vai trò Người
     duyệt app, giới hạn chung 30 giây với webhook; nhà phát triển không có nút này. Nếu "quản trị" là
     vai trò khác (ví dụ Quản trị hệ thống) hay là vai trò Quản trị của tài khoản nhà phát triển thì
     cần đổi lại.

## Cập nhật app con và PR #6 (17/12/2026)

Đánh số từ 212: PR #6 (gộp nhánh dev của Azure DevOps) đã dùng số 197–211 cho các câu hỏi của Azure.

212. **PR #6 (nhánh dev từ Azure DevOps) đã sửa để gộp.** Ngày 17/12/2026 chủ dự án yêu cầu sửa PR #6 cho an toàn
     rồi gộp. Đã sửa: gộp `main` mới nhất (giải xung đột `store_web.rs`, `launcher.rs`, QUESTIONS.md); giữ số
     migration của `main` (0023–0027, mọi CSDL đang chạy `main` đã áp dụng) và chuyển migration mới của nhánh dev
     thành 0028–0031; `tuf_queue.rs` bỏ `fetch_update` đã ngừng dùng; tách 14 yêu cầu OpenSpec quá dài (50/50 thay
     đổi hợp lệ); `f-dev` giữ quyền chạy khi đóng gói Linux trên Windows; `storage-migrate files` nhận cả đường dẫn
     Windows (`C:\...`, `\\máy\...`), trước đây chỉ nhận `/...` nên bỏ sót tệp cũ trên máy chủ Windows. Quét bí mật bằng `veco-codescan` trên mọi
     dòng PR thêm (76 commit) chỉ thấy mẫu trong test, quy tắc của bộ quét và khóa TOTP ví dụ đã có trên `main`.
     Còn mở: (a) CSDL dev trên Azure DevOps đã chạy số migration cũ của nhánh dev (0023_upcoming_apps…0026_repo_links)
     phải tạo lại hoặc sửa `_sqlx_migrations` trước khi chạy bản gộp; (b) ba bước `curl https://sh.rustup.rs | sh`
     trong `ci/desktop-stages.yml` (máy dựng macOS/Linux) nên ghim phiên bản hoặc cài sẵn rustup; (c) các mục
     "Chưa xong" trong mô tả PR (thử tay trang quản trị, dựng desktop Windows, ô số dư V-Coin khi V-Coin ẩn) chưa
     làm; (d) trên máy Windows có Microsoft Defender, test E2E `attachments_are_scanned_before_download` trả 503 vì
     Defender xóa tệp tạm chứa chuỗi thử EICAR trước khi đổi tên (nơi lưu tệp mới ghi tệp tạm rồi đổi tên); CI
     Linux không bị. Ai xử lý (a) và (b)?
213. **Thư viện `tar` cũ trong công cụ của VietCell.** Quét VietCell `4cd98e8` có 21 phát hiện high, đều là npm
     `tar` 7.5.24 trong `package-lock.json` ở gốc repo. Tệp này chỉ cài công cụ OpenSpec cho người phát triển,
     không vào gói V-Eco. Có đề nghị nhóm VietCell nâng `@fission-ai/openspec` hoặc `tar` không?
214. **VietWord ghi cấu hình MCP vào app khác.** VietWord `fa5a0d3` có nút "Thêm vào Claude Desktop" và "Thêm vào
     Cursor": khi người dùng bấm, VietWord thêm máy chủ MCP của mình vào `claude_desktop_config.json` hoặc
     `~/.cursor/mcp.json` (giữ phần cấu hình đã có, không sửa tệp sai định dạng JSON). Có chấp nhận app trong Cửa
     hàng sửa cấu hình của app khác theo cách này không, hay cần ghi rõ trong trang app và quyền của gói?
215. **VietMail chưa có bản phát hành mới.** Nhánh `main` của VietMail đã thêm 40 commit sau v0.1.0 (AI viết lại
     thư, OpenPGP và S/MIME, kiểm tra chính tả, hẹn giờ gửi...) nhưng chưa có ZIP phát hành mới. V-Eco chỉ ký nguyên
     ZIP phát hành của VietMail (`integrations/vietmail/DESKTOP_PACKAGE`) nên Cửa hàng vẫn là v0.1.0. Có đề nghị nhóm
     VietMail phát hành bản mới không?
216. **VietBrowser vẫn chưa tích hợp.** Từ lần xem ngày 16/12/2026 (câu 185), VietBrowser chỉ thêm một commit (biểu
     tượng trên Windows, bản vá 0038) và chưa có bản phát hành mới; các vấn đề của câu 185 còn nguyên. Giữ chưa tích
     hợp?

## Thay đổi hide-local-ai-and-binhai (17/12/2026)

217. **Người đã chọn "Trên máy này" khi Local AI bị ẩn.** Máy chủ coi mọi tài khoản dùng AI đám mây nhưng giữ
     nguyên lựa chọn đã lưu, nên bật lại `FECO_LOCAL_AI=true` thì những tài khoản đó lại chạy AI trên máy. Có cần
     báo cho họ (thông báo trong VietLauncher hoặc email) rằng câu hỏi AI giờ gửi lên máy chủ V-Eco không?
218. **BinhAI Office đã cài trên máy người dùng.** Khi bị ẩn, BinhAI Office không còn trong Thư viện của
     VietLauncher và Ứng dụng của tôi, nhưng gói vẫn nằm trên máy và trong kho TUF (không thu hồi). Có cần thu
     hồi gói hoặc gỡ khỏi máy người dùng, hay chỉ ẩn như hiện nay?
219. **Bao lâu thì bật lại.** Hai công tắc mặc định ẩn trên mọi máy chủ. Khi nào bật lại Local AI và BinhAI
     Office, và có cần ẩn thêm app nào khác (ví dụ app có trợ lý AI dùng khóa riêng như VietPDF) không?

## Bỏ Mentor khỏi job quét CI (17/12/2026)

220. **Repo nguồn của Mentor không còn.** `https://github.com/katD2707/agent-mentor-maximum-experience` trả
     404 (cả trang và API GitHub) nên job `integration-scan` và workflow quét hằng tuần không tải được mã ở
     commit ghim (`5ad3c9f` bản web, `c7ac6f2` gói desktop) và đỏ. Theo yêu cầu của chủ dự án, hai lần quét
     Mentor đã bỏ khỏi `scripts/scan-integrations-all.sh`. Mentor 0.2.2 (web) và 0.2.4 (desktop) vẫn ở Cửa
     hàng nhưng không còn được quét lại khi có lỗ hổng thư viện mới. Repo đã đổi tên, chuyển sang riêng tư
     hay bị xóa? Có giữ Mentor trong Cửa hàng, tạm ẩn (`FECO_HIDDEN_APPS`), hay thu hồi?
     Cập nhật 17/12/2026: chủ dự án yêu cầu tạm ẩn Mentor (thay đổi hide-mentor); gói chưa thu hồi. Có cần thu
     hồi hay gỡ khỏi máy người đã cài không?

## Tải gói trên trang Store và trang tải VietLauncher (đánh số lại từ 221 sau khi gộp main)

221. **Tải gói app trên trang chi tiết Store (08/12/2026, `GET /store/{id}/download?platform=…`).**
     Theo yêu cầu của chủ dự án: trang `/store/{id}` có khu "Tải xuống". Trang nhận ra hệ điều hành
     của người xem từ `Sec-CH-UA-Platform` hoặc `User-Agent` rồi chọn sẵn bản phù hợp; người xem đổi
     được, và lựa chọn được nhớ trong trình duyệt (`localStorage`). Gói lấy từ nơi lưu gói (Blob,
     `packages_store`), bản ổn định mới nhất cho từng nền tảng. Spec chỉ nói cài qua VietLauncher,
     nên cần xác nhận:
     - App miễn phí: ai cũng tải được, không cần đăng nhập. Có cần đăng nhập không?
     - App trả phí: cần đăng nhập và đã mua (hoặc là chủ app). Chưa có tiền lệ, đang làm như vậy.
     - Chỉ tính bản kênh ổn định đã phát hành 100%: bản beta và bản đang phát hành dần không tải
       được trên web.
     - Mac: trình duyệt không cho biết chip. Khi có cả bản Apple silicon lẫn Intel, trang chọn sẵn
       bản Intel (chạy được trên cả hai loại máy, qua Rosetta) và nhắc cách xem chip; Chrome và Edge
       báo chip ARM thì trang chuyển sang Apple silicon.
     - Tải trên web không kiểm chữ ký TUF như VietLauncher và không tự cập nhật. Có cần hiện SHA-256 cạnh
       nút tải, và có ghi lượt tải (hiện không ghi) không?
     - Cần thêm Requirement và Scenario vào spec `app-catalog`.
     - **Đã trả lời (15/12/2026):** chủ dự án quyết định web **không cho tải gói app**. Nút trên trang
       Store chỉ mở VietLauncher tới trang app (`vn.feco.launcher://store/{id}`), cài trong VietLauncher.
       Khu "Tải xuống" và route `GET /store/{id}/download` đã bỏ (openspec `launcher-open-from-web`).

222. **Nguồn tệp VietLauncher cho trang `/download` (15/12/2026).** Bản zip VietLauncher nằm trong
     container Blob `downloads` (riêng tư, đọc bằng SAS) và trong kho TUF (tên tệp có mã băm), nên
     chưa có địa chỉ công khai cố định. Máy chủ chỉ đọc SAS cấp container từ tệp
     (`feco-storage::blob`, không giữ khóa tài khoản), nên không tạo được SAS riêng cho từng tệp, và
     không được đưa SAS container cho người dùng. Cần chọn nơi trang tải lấy tệp.
     **Đã trả lời một phần (16/12/2026): luồng bấm tải.** Chủ dự án chọn "bấm là tải ngay": nút tải
     trên header, trên trang app và trên `/download` trỏ tới `/download/{os}` (`auto` thì máy chủ
     nhận diện hệ điều hành bằng `Sec-CH-UA-Platform`/`User-Agent`, không nhận diện bằng JavaScript).
     Trang này bắt đầu tải bằng `<meta http-equiv="refresh">` (không cần JavaScript), có liên kết
     "Tải lại" và các bước cài riêng cho Windows, macOS, Linux; giữ `?app={id}` (câu 224). Không nhận
     ra hệ điều hành (điện thoại, trình duyệt lạ) hoặc chưa có bản thì chuyển về trang chọn
     `/download`. Liên kết tải trên trang app đổi từ `/download?app={id}` thành
     `/download/auto?app={id}`.
     **Đã trả lời (17/12/2026): nguồn tệp là kho TUF.** Chủ dự án chọn lấy tự động từ kho TUF mà
     máy chủ đã phục vụ công khai ở `/tuf/`: mỗi hệ điều hành lấy target `custom.app = feco-launcher`,
     `custom.platform` là `windows-x64`, `macos-arm64`, `linux-x64` (như pipeline dựng), không riêng
     tư, chưa thu hồi, phiên bản cao nhất theo semver, tải qua `/tuf/targets/{sha256}.{tên}`. Máy chủ
     đọc kho qua `tough` (`feco_tuf::Repo::published`), giữ kết quả theo ETag của `timestamp.json`.
     Kho TUF là nguồn duy nhất, không có cấu hình địa chỉ tải riêng; cần CDN thì đặt trước `/tuf/`
     (target có `Cache-Control: immutable`). Không cần container công khai hay SAS. Còn mở: có hiện
     mã SHA-256 trên trang tải không.

223. **VietLauncher macOS cần gói `.app` để mở từ web (15/12/2026).** macOS chỉ đăng ký scheme
     `vn.feco.launcher` qua `CFBundleURLTypes` trong `Info.plist` của một gói `.app`; bản macOS hiện
     là tệp chạy trong zip nên chưa mở được từ trang web. Cần đổi pipeline đóng gói
     (`ci/desktop-stages.yml`) sang `VietLauncher.app` (kèm ký mã và notarize nếu phát hành rộng).
     **Cập nhật (25/12/2026):** pipeline đã dựng `VietLauncher.app` có `CFBundleURLTypes` (thay đổi
     `launcher-macos-app-bundle`), nên đường dẫn web mở được VietLauncher. Còn mở: macOS gửi URL qua Apple Event
     chứ không qua tham số dòng lệnh, VietLauncher chưa nhận nên chưa chuyển tới đúng trang app.

224. **Mở lại app sau khi tải VietLauncher (16/12/2026).** Máy chưa có VietLauncher thì người dùng bấm
     "Mở trong VietLauncher" trên `/store/{id}`, tải VietLauncher, chạy lần đầu, nhưng VietLauncher mở ở
     trang chủ: mã app bị mất. **Đã trả lời (16/12/2026):** chủ dự án chọn cách chỉ sửa web: liên kết
     tải trên trang app là `/download?app={id}`; trang tải kiểm mã app (đúng dạng, đang hiện trong
     Store, không phải app web) và thêm khối "Đã cài và mở VietLauncher?" với nút
     `vn.feco.launcher://store/{id}`. Mã sai hoặc không có thì bỏ qua, trang tải hiện bình thường.
     Không ghi lại app đang chờ mở theo tài khoản (cách "hẹn qua tài khoản" để sau). Giới hạn: phải
     chạy VietLauncher ít nhất một lần để đăng ký scheme; macOS chưa mở được (câu 223).

225. **Giao diện VietLauncher lệch với spec `vietsoft-design-system` (16/12/2026).** Scenario
     "Giao diện mặc định" của spec launcher ghi nền `#EEF2FF`, nút chính `#4F46E5`, phông DM Sans và
     tiêu đề cửa sổ "VietSoft". Chủ dự án yêu cầu (16/12/2026) làm VietLauncher hoàn toàn theo trang
     "Kiểu App Store" của canvas thiết kế "V-Launcher — layout desktop": nền `#F5F5F7`/trắng, màu nhấn
     xanh ngọc `#0F766E` (nền nhạt `#E3F4F1`), phông Inter, chỉ chủ đề sáng trước, bỏ chọn phong cách
     và màu nhấn; thanh bên có Khám phá, Danh mục, Cập nhật, Thư viện, ô tìm ở thanh bên. Launcher đã
     làm theo (`clients/feco-launcher/src/vs.rs`, `main.rs`). Cần: (a) sửa spec launcher (scenario
     màu, điều hướng mới, ô tìm ở thanh bên; trang Cửa hàng không còn bố cục lưới/danh sách, chỉ Thư
     viện còn); (b) màu nhấn xanh ngọc khác màu cam của web VietSoft: giữ khác nhau hay thống nhất;
     (c) **đã trả lời (16/12/2026):** chủ dự án chọn Inter cho VietLauncher; `ttf` 400/700 chuyển từ
     các tệp `woff2` có sẵn (`assets/fonts/inter/README.md`), phông hệ thống chỉ làm dự phòng; (d) tiêu đề cửa sổ vẫn là "VietLauncher" hay đổi thành "VietSoft".
     (e) **đã làm theo yêu cầu chủ dự án (16/12/2026):** trang chi tiết app mở ngay trong cửa sổ chính
     (nút quay lại, trước/sau), không còn cửa sổ chi tiết riêng; cần sửa requirement "Cửa sổ con là
     cửa sổ chặn" (thay đổi launcher-logos-and-updates): Cài đặt cũng mở thành hộp thoại ngay trong cửa
     sổ chính (16/12/2026), nên launcher không còn cửa sổ con nào; bỏ requirement đó và scenario "Cửa sổ ở
     giữa màn hình". Trang có mục
     "Xem trước" hiện ảnh chụp màn hình lấy từ máy chủ như trang Store trên web (`GET
     /v1/catalog/{id}`; phần mềm sắp ra mắt: `GET /v1/upcoming` trả thêm `shots`, `intro`,
     `features`), chỉ nhận ảnh trên chính máy chủ, tối đa 8 ảnh, 8 MB mỗi ảnh. Thanh trạng thái dưới
     cùng đổi thành toast (thông báo tự ẩn sau 4 giây, lỗi giữ tới khi đóng). Cần thêm Requirement và
     Scenario cho các điểm này vào spec launcher.

226. **Chọn vai trò sau khi đăng ký bằng Google/GitHub (16/12/2026).** Đăng ký bằng mật khẩu hỏi vai
     trò ngay trên biểu mẫu; đăng ký bằng Google/GitHub đi thẳng qua Kratos nên tài khoản luôn là
     Người dùng phổ thông, và người dùng khó tìm thấy trang `/account/role`. **Đã trả lời
     (16/12/2026):** chủ dự án yêu cầu (1) thêm mục "Vai trò" vào menu Tài khoản ở header, (2) lần
     đầu đăng nhập bằng Google/GitHub, nếu tài khoản tạo trong 10 phút, vai trò mặc định và chưa từng
     xin vai trò, `/auth/after-login` chuyển tới `/account/role?welcome=1&next=…`: tiêu đề "Bạn dùng
     V-Eco để làm gì?", chọn vai trò như trang Vai trò (vẫn cần quản trị viên duyệt) hoặc "Bỏ qua, để
     sau" về đích ban đầu. Không lưu thêm trạng thái: tài khoản quá 10 phút thì không hỏi lại.

227. **Bản VietLauncher cho Mac chip Intel (17/12/2026).** Pipeline desktop chỉ dựng VietLauncher
     `macos-arm64` (`azure-pipelines-desktop.yml`), nên Mac chip Intel chưa có bản chạy được. Trình
     duyệt trên Mac không cho biết loại chip (Safari trên M1 vẫn báo "Intel Mac OS X"), nên trang
     `/download` không tự chọn được. Hiện trang tải liệt kê mọi bản trong kho TUF kèm loại máy và ghi
     chú "Bản macOS hiện chỉ chạy trên máy Mac dùng chip Apple (M1 trở lên)" khi kho chỉ có bản
     `macos-arm64` (spec app-catalog "Trang tải VietLauncher"). Cần chọn: dựng thêm `macos-x64` (trang
     tải tự hiện "macOS (Intel)", không phải sửa code), dựng bản universal, hay không hỗ trợ Mac Intel.

228. **Tên tệp phát hành VietLauncher (19/12/2026).** Chủ dự án yêu cầu tệp VietLauncher người dùng tải về
     mang tên VietLauncher (thay đổi `vietlauncher-file-name`): nay là `VietLauncher-<phiên bản>-<nền tảng>.zip`.
     Đã chọn giữ nguyên, cần chủ dự án xác nhận: (a) mã app `feco-launcher` trong kho TUF (đổi thì
     VietLauncher đã cài không tìm thấy bản cập nhật); (b) tên artifact `f-launcher-<nền tảng>` của pipeline
     (nội bộ; thư mục Blob đã đổi thành `downloads/vietlauncher/` ở thay đổi `github-desktop-release`); (c) gói tổng
     `feco-<phiên bản>-<target>.zip` của GitHub Release (gồm máy chủ, VietLauncher, VietBuilder; không phải
     tệp tải từ trang `/download`). Kho dev vẫn còn `feco-launcher-1.17.0-windows-x64.zip`; bản cũ hơn không
     ảnh hưởng vì trang tải chọn bản mới nhất.

229. **Đăng nhập F-Eco của VietMeet (21/12/2026).** VietMeet `88c4094` (mốc M16) có đường đăng nhập F-Eco: máy chủ
     VietMeet (`apps/api-rs`, `src/v1/feco.rs`) gửi mã khởi chạy hoặc mã ủy quyền tới `POST {VIETMEET_FECO_URL}/v1/exchange`
     kèm client secret và nhận lại danh tính (tổ chức, `sub` theo cặp). Máy chủ V-Eco không có đường `/v1/exchange`: V-Eco
     cấp danh tính qua OIDC của Hydra (mã ủy quyền, `/oauth2/token`). Bản trong kho dev dựng từ commit này nên chưa đăng nhập
     được bằng V-Eco. Cần chủ dự án chọn: đề nghị nhóm VietMeet dùng OIDC chuẩn như Mentor (client OAuth phía máy chủ, scope
     `openid profile email`), hay V-Eco thêm đường đổi mã cho app (một thay đổi OpenSpec riêng).

230. **DMG, app đóng kèm và ký mã macOS (25/12/2026).** `package.sh --with-apps`
     đóng kèm VietCalendar, VietMeet, VietNotion, VietWord vào `VietLauncher.app` vì kho TUF chưa có gói macOS của app
     con. Đã chọn: pipeline không bật tùy chọn này. Cần chủ dự án quyết định: (a) phát hành bản có app đóng kèm, hay ký 4
     gói macOS vào kho TUF (khi đó Cửa hàng tự dùng gói trong kho, không cần đóng kèm); (b) giấy phép của VietMeet và
     VietWord: hai repo chưa công bố giấy phép, VietMeet còn dùng FFmpeg LGPL (mục 193), nên chưa nên phát hành ra ngoài;
     (c) tài khoản Apple Developer để ký Developer ID và notarize. Gói của 4 app hiện ký ad-hoc, nên bản có app đóng kèm
     khó qua notarize tới khi các nhóm app ký lại; bản không đóng kèm thì không vướng.
