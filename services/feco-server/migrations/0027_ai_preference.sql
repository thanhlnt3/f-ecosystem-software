-- Nơi chạy AI cho app con của mỗi tài khoản (thay đổi ai-cloud-or-local): 'cloud' (máy suy luận
-- của V-Eco) hoặc 'local' (VietLauncher trên máy người dùng). Không có dòng nghĩa là 'cloud'.
-- Xóa khi xóa tài khoản.

CREATE TABLE ai_preferences (
    user_id UUID PRIMARY KEY,
    mode TEXT NOT NULL CHECK (mode IN ('cloud', 'local')),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
