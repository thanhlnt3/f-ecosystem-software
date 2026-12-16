//! Chạy thật AI tại chỗ với gói `veco-local-ai` đã sắp (spec local-ai, task 3.1): VietLauncher chạy
//! `llama-server` của gói khi app đầu tiên hỏi, chuyển tiếp qua proxy có khóa riêng, đếm lượt.
//! Cần gói thật (vài GB) nên bỏ qua mặc định:
//!
//!   FECO_LOCAL_AI_PKG=E:/F-Eco/VietAI/dist/0.1.0 cargo test -p feco-launcher --test local_ai_real -- --ignored --nocapture
//!
//! Thêm gói mô hình và chọn mô hình đó (thay đổi local-ai-model-choice):
//!
//!   FECO_LOCAL_AI_MODEL_PKG=E:/F-Eco/VietAI/dist/models/qwen3.5-4b/0.1.0 FECO_LOCAL_AI_MODEL=qwen3.5-4b

use feco_launcher::events::EventLog;
use feco_launcher::local_ai::{detect_hardware, LocalAi, Status};
use std::path::PathBuf;
use std::time::Instant;

#[tokio::test]
#[ignore = "cần gói AI tại chỗ thật: đặt FECO_LOCAL_AI_PKG"]
async fn real_runtime_answers_through_the_proxy() {
    let pkg = PathBuf::from(std::env::var("FECO_LOCAL_AI_PKG").expect("đặt FECO_LOCAL_AI_PKG"));
    let tmp = tempfile::tempdir().unwrap();
    let hw = detect_hardware();
    println!("phần cứng: {hw:?}");
    let ai = LocalAi::new(
        tmp.path().join("local-ai"),
        hw,
        true,
        EventLog::new(tmp.path().join("events.jsonl")),
    );
    let addr = ai.serve().await.unwrap();
    let extra: Vec<PathBuf> = std::env::var("FECO_LOCAL_AI_MODEL_PKG")
        .ok()
        .map(PathBuf::from)
        .into_iter()
        .collect();
    ai.set_bundles(Some(pkg), extra);
    let preferred = std::env::var("FECO_LOCAL_AI_MODEL").ok();
    ai.set_preferred(preferred.clone());
    println!(
        "mô hình đã cài: {:?}",
        ai.models()
            .iter()
            .map(|m| (&m.id, m.fits))
            .collect::<Vec<_>>()
    );
    let Status::Ready { model } = ai.status() else {
        panic!("gói không dùng được trên máy này: {:?}", ai.status());
    };
    println!("mô hình: {model}");
    let key = ai.register("ai-demo").unwrap();
    let http = reqwest::Client::new();
    let base = format!("http://{addr}/v1");
    if let Some(id) = &preferred {
        let models: serde_json::Value = http
            .get(format!("{base}/models"))
            .bearer_auth(&key)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(models["data"][0]["id"], id.as_str(), "{models}");
    }

    // Khóa sai không chạm tới runtime.
    let res = http
        .get(format!("{base}/models"))
        .bearer_auth("khoa-sai")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);

    let started = Instant::now();
    let res = http
        .post(format!("{base}/chat/completions"))
        .bearer_auth(&key)
        .json(&serde_json::json!({
            "messages": [{"role": "user", "content": "Thủ đô của Việt Nam là gì? Trả lời một câu ngắn."}],
            "max_tokens": 64,
            "chat_template_kwargs": {"enable_thinking": false}
        }))
        .send()
        .await
        .unwrap();
    let status = res.status();
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    let answer = body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default();
    println!(
        "trả lời sau {:.0?}: {answer}\nusage: {}",
        started.elapsed(),
        body["usage"]
    );
    assert!(answer.contains("Hà Nội"), "{body}");
    assert!(
        matches!(ai.status(), Status::Running { .. }),
        "{:?}",
        ai.status()
    );
    assert_eq!(ai.usage(), vec![("ai-demo".to_owned(), 1)]);

    ai.unregister(&key);
    let res = http
        .get(format!("{base}/models"))
        .bearer_auth(&key)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401, "khóa hết hiệu lực khi app đóng");
    ai.stop().await;
    assert!(
        matches!(ai.status(), Status::Ready { .. }),
        "{:?}",
        ai.status()
    );
}
