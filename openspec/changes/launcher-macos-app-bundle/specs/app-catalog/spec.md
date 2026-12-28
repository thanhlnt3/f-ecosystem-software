# Spec Delta

## Purpose

Bổ sung cho capability `app-catalog`: trang tải VietLauncher đưa DMG cho macOS.

## ADDED Requirements

### Requirement: Trang tải đưa DMG cho macOS
Kho phân phối có DMG và zip của cùng phiên bản VietLauncher cho một loại máy Mac thì trang `/download` SHALL tải DMG và hướng dẫn cài bằng DMG. DMG MUST không hiện thành một loại máy riêng, và MUST không được chọn khi có bản zip mới hơn.

#### Scenario: Người dùng Mac tải DMG
- **GIVEN** kho có VietLauncher 1.26.6 cho `macos-arm64` dạng zip và DMG
- **WHEN** người dùng Mac bấm tải ở `/download`
- **THEN** tệp tải về là DMG
- **AND** trang hướng dẫn kéo VietLauncher vào Applications và bấm Open Anyway ở lần mở đầu

#### Scenario: Bản mới hơn chỉ có zip
- **GIVEN** kho có DMG 1.26.6 và zip 1.26.7 cho `macos-arm64`
- **WHEN** người dùng Mac bấm tải ở `/download`
- **THEN** tệp tải về là zip 1.26.7
