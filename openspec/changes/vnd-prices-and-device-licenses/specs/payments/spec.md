# Spec Delta

## Purpose

Bổ sung cho capability `payments`: đơn mua app là một loại khoản phải thu.

## ADDED Requirements

### Requirement: Đơn mua app
Mỗi lần mua app bằng ₫ MUST tạo một đơn mua app có mã riêng (`MUA-` và số thứ tự) và một khoản phải thu bằng đúng giá app. Khoản này MUST được thanh toán, xác minh, truy vấn, đối soát và hoàn tiền theo cùng quy tắc với đơn xây app. Mô tả gửi cổng MUST NOT chứa email hay tên người mua. Đơn mua app MUST hiện trong lịch sử thanh toán của người mua.

#### Scenario: Lịch sử thanh toán có đơn mua app
- **GIVEN** người dùng đã trả tiền một đơn mua app
- **WHEN** người dùng mở trang lịch sử thanh toán
- **THEN** giao dịch hiện với mã `MUA-...`, số tiền ₫ và liên kết tới trang app
