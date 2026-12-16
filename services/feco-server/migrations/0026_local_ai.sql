-- AI tự host cho app con (spec local-ai): công tắc của quản trị viên và số lượt dùng.
-- Không lưu câu hỏi hay câu trả lời; số lượt bị xóa sau 90 ngày và khi xóa tài khoản.

CREATE TABLE ai_settings (
    id BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (id),
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    updated_by UUID,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO ai_settings (id) VALUES (TRUE);

CREATE TABLE ai_usage (
    id BIGSERIAL PRIMARY KEY,
    user_id UUID NOT NULL,
    client_id TEXT NOT NULL,
    prompt_tokens BIGINT NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    completion_tokens BIGINT NOT NULL DEFAULT 0 CHECK (completion_tokens >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ai_usage_created ON ai_usage (created_at);
CREATE INDEX ai_usage_client ON ai_usage (client_id, created_at);
CREATE INDEX ai_usage_user ON ai_usage (user_id);
