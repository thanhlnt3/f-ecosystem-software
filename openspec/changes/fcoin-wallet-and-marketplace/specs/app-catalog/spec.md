# Spec Delta

## Purpose

Bổ sung cho capability `app-catalog`: giá app bằng V-Coin.

## ADDED Requirements

### Requirement: Giá app bằng V-Coin
Giá app trong V-Store SHALL tính bằng nguyên V-Coin; 0 là miễn phí.
- Trang app hiện giá V-Coin kèm số tiền quy đổi theo tỷ giá hiện hành, và nút "Mua · N V-Coin" khi người dùng chưa có quyền sử dụng.
- Nhà phát triển SHALL đặt giá ở trang app trong Cổng nhà phát triển, từ 0 đến 1.000.000 V-Coin.
- Giá cũ bằng đồng MUST được đổi sang V-Coin theo 1.000 ₫ một V-Coin, làm tròn lên.

#### Scenario: Trang app có giá
- **GIVEN** app giá 49 V-Coin, tỷ giá 1.000 ₫
- **WHEN** người dùng chưa mua mở trang app
- **THEN** trang ghi "49 V-Coin (≈ 49.000 ₫)" và có nút "Mua · 49 V-Coin"

#### Scenario: Nhà phát triển đặt giá
- **WHEN** chủ tài khoản nhà phát triển đặt giá app là 99 V-Coin
- **THEN** V-Store hiện giá 99 V-Coin, và bộ lọc "Miễn phí" không còn liệt kê app đó
