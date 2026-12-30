use crate::langs::{auto_target_rule, prompt_name, qwen_mt_source, qwen_mt_target, resolve_target};
use crate::styles::Style;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
pub struct LlmClient {
    http: reqwest::Client,
}

impl LlmClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .user_agent("Translune/0.1")
            .build()
            .unwrap_or_default();
        Self { http }
    }

    /// 流式调用 OpenAI 兼容的 /chat/completions 接口
    pub async fn stream_chat<F>(
        &self,
        req: &ChatRequest,
        cancel: Arc<AtomicBool>,
        mut on_delta: F,
    ) -> Result<StreamOutcome, String>
    where
        F: FnMut(&str) + Send,
    {
        let url = normalize_endpoint(&req.base_url);
        let body = req.body(true);

        let mut rb = self
            .http
            .post(&url)
            .header("Accept", "text/event-stream")
            .json(&body);
        let key = req.api_key.trim();
        if !key.is_empty() {
            rb = rb.header("Authorization", format!("Bearer {key}"));
        }

        let resp = rb.send().await.map_err(|e| net_error(&e))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_error(status, &text));
        }

        let is_sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.contains("text/event-stream"))
            .unwrap_or(false);

        if !is_sse {
            // 服务端未启用流式：一次性返回完整 JSON
            let text = resp.text().await.map_err(|e| format!("读取响应失败：{e}"))?;
            let v: Value = serde_json::from_str(&text).map_err(|_| "模型返回了无法解析的响应".to_string())?;
            if let Some(err) = v.get("error") {
                return Err(error_text(err));
            }
            let content = extract_delta(&v).ok_or_else(|| "模型返回内容为空".to_string())?;
            on_delta(&content);
            return Ok(StreamOutcome {
                text: content,
                cancelled: false,
            });
        }

        let mut stream = resp.bytes_stream();
        let mut buf: Vec<u8> = Vec::new();
        let mut joiner = StreamJoiner::new(req.cumulative_stream());

        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::SeqCst) {
                return Ok(StreamOutcome {
                    text: joiner.text().to_string(),
                    cancelled: true,
                });
            }
            let chunk = chunk.map_err(|e| format!("读取模型输出中断：{e}"))?;
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line_bytes);
                if let Some(delta) = parse_sse_line(line.trim_end_matches(['\r', '\n']))? {
                    let piece = joiner.push(&delta);
                    if !piece.is_empty() {
                        on_delta(&piece);
                    }
                }
            }
        }

        if !buf.is_empty() {
            let line = String::from_utf8_lossy(&buf);
            if let Some(delta) = parse_sse_line(line.trim_end_matches(['\r', '\n']))? {
                let piece = joiner.push(&delta);
                if !piece.is_empty() {
                    on_delta(&piece);
                }
            }
        }

        if cancel.load(Ordering::SeqCst) {
            return Ok(StreamOutcome {
                text: joiner.text().to_string(),
                cancelled: true,
            });
        }
        let full = joiner.into_text();
        if full.trim().is_empty() {
            return Err("模型没有返回内容，请检查模型名称或稍后重试".into());
        }
        Ok(StreamOutcome {
            text: full,
            cancelled: false,
        })
    }

    /// 非流式调用，用于测试连接
    pub async fn chat_once(&self, req: &ChatRequest) -> Result<String, String> {
        let url = normalize_endpoint(&req.base_url);
        let body = req.probe_body();
        let mut rb = self.http.post(&url).json(&body);
        let key = req.api_key.trim();
        if !key.is_empty() {
            rb = rb.header("Authorization", format!("Bearer {key}"));
        }
        let resp = rb.send().await.map_err(|e| net_error(&e))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(friendly_error(status, &text));
        }
        let text = resp.text().await.map_err(|e| format!("读取响应失败：{e}"))?;
        let v: Value = serde_json::from_str(&text).map_err(|_| "模型返回了无法解析的响应".to_string())?;
        if let Some(err) = v.get("error") {
            return Err(error_text(err));
        }
        extract_delta(&v).ok_or_else(|| "模型返回内容为空".to_string())
    }
}

impl Default for LlmClient {
    fn default() -> Self {
        Self::new()
    }
}

/// 请求内容：通用 OpenAI 兼容对话，或 Qwen-MT 翻译接口
pub enum RequestKind {
    Chat { system: String, user: String },
    QwenMt { text: String, source_lang: String, target_lang: String },
}

pub struct ChatRequest {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub temperature: f32,
    pub kind: RequestKind,
}

impl ChatRequest {
    /// 请求体。Qwen-MT 只接受一条 user 消息（内容为待翻译文本），并必须携带 translation_options。
    pub fn body(&self, stream: bool) -> Value {
        match &self.kind {
            RequestKind::Chat { system, user } => json!({
                "model": self.model,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": user }
                ],
                "temperature": self.temperature,
                "stream": stream
            }),
            RequestKind::QwenMt { text, source_lang, target_lang } => json!({
                "model": self.model,
                "messages": [{ "role": "user", "content": text }],
                "translation_options": { "source_lang": source_lang, "target_lang": target_lang },
                "temperature": self.temperature,
                "stream": stream
            }),
        }
    }

    /// 测试连接用的非流式请求体
    pub fn probe_body(&self) -> Value {
        let mut v = self.body(false);
        if matches!(self.kind, RequestKind::Chat { .. }) {
            v["temperature"] = json!(0.0);
            v["max_tokens"] = json!(16);
        }
        v
    }

    /// 流式分片是否为累积式：qwen-mt-plus 每次返回「目前已生成的完整序列」，其余模型返回增量
    pub fn cumulative_stream(&self) -> bool {
        matches!(self.kind, RequestKind::QwenMt { .. }) && self.model.to_ascii_lowercase().contains("plus")
    }
}

/// 把流式分片拼成完整文本：增量式分片直接追加；累积式分片只把新增的后缀交给调用方
pub struct StreamJoiner {
    full: String,
    cumulative: bool,
}

impl StreamJoiner {
    pub fn new(cumulative: bool) -> Self {
        Self { full: String::new(), cumulative }
    }

    /// 追加一个分片，返回需要交给调用方的新增文本
    pub fn push(&mut self, chunk: &str) -> String {
        if self.cumulative && chunk.len() >= self.full.len() && chunk.starts_with(&self.full) {
            let keep = self.full.len();
            self.full.clear();
            self.full.push_str(chunk);
            self.full[keep..].to_string()
        } else {
            self.full.push_str(chunk);
            chunk.to_string()
        }
    }

    pub fn text(&self) -> &str {
        &self.full
    }

    pub fn into_text(self) -> String {
        self.full
    }
}

pub struct StreamOutcome {
    pub text: String,
    pub cancelled: bool,
}

/// 把用户填写的 Base URL 规范成完整的 chat/completions 端点
pub fn normalize_endpoint(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.is_empty() {
        return "https://api.openai.com/v1/chat/completions".into();
    }
    if b.ends_with("/chat/completions") {
        return b.to_string();
    }
    // DeepSeek 官方端点不带 /v1（见 api-docs.deepseek.com）
    if b == "https://api.deepseek.com" || b == "http://api.deepseek.com" {
        return format!("{b}/chat/completions");
    }
    if b.ends_with("/v1") || b.ends_with("/v4") || b.ends_with("/openai") {
        return format!("{b}/chat/completions");
    }
    format!("{b}/v1/chat/completions")
}

/// 解析一行 SSE 数据，返回本次增量文本
pub fn parse_sse_line(line: &str) -> Result<Option<String>, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(':') {
        return Ok(None);
    }
    let Some(rest) = line.strip_prefix("data:") else {
        return Ok(None);
    };
    let payload = rest.trim();
    if payload.is_empty() || payload == "[DONE]" {
        return Ok(None);
    }
    let Ok(v) = serde_json::from_str::<Value>(payload) else {
        return Ok(None);
    };
    if let Some(err) = v.get("error") {
        return Err(error_text(err));
    }
    Ok(extract_delta(&v))
}

pub fn extract_delta(v: &Value) -> Option<String> {
    let choice = v.get("choices")?.get(0)?;
    for path in [("delta", "content"), ("message", "content")] {
        if let Some(content) = choice.get(path.0).and_then(|d| d.get(path.1)) {
            if let Some(s) = content.as_str() {
                return Some(s.to_string());
            }
            if let Some(arr) = content.as_array() {
                let joined: String = arr
                    .iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect();
                if !joined.is_empty() {
                    return Some(joined);
                }
            }
        }
    }
    choice.get("text").and_then(|t| t.as_str()).map(|s| s.to_string())
}

fn error_text(err: &Value) -> String {
    err.get("message")
        .and_then(|m| m.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| err.to_string())
}

fn net_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "连接模型服务超时，请检查网络或 Base URL".into()
    } else if e.is_connect() {
        format!("无法连接到模型服务，请检查网络与 Base URL（{e}）")
    } else {
        format!("请求失败：{e}")
    }
}

fn friendly_error(status: reqwest::StatusCode, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").map(error_text).or_else(|| v.get("message").and_then(|m| m.as_str()).map(|s| s.to_string())))
        .unwrap_or_else(|| body.trim().chars().take(200).collect());
    let base = match status.as_u16() {
        400 => "请求被拒绝（400），可能是模型名称或参数有误",
        401 | 403 => "API Key 无效或没有权限（401/403），请在设置中检查密钥",
        404 => "接口或模型不存在（404），请检查 Base URL 与模型名称",
        429 => "请求过于频繁或额度不足（429），请稍后再试",
        500..=599 => "模型服务暂时不可用（5xx），请稍后重试",
        _ => "模型接口返回错误",
    };
    if detail.is_empty() {
        base.to_string()
    } else {
        format!("{base}：{detail}")
    }
}

/// 判断错误是否属于「模型不可用或额度用完」，用于自动切换到其他已保存的模型。
/// 只在请求尚未输出任何内容时才会切换，避免把两次输出拼在一起。
pub fn is_model_unavailable(message: &str) -> bool {
    let m = message.to_lowercase();
    const KEYS: [&str; 22] = [
        "401", "402", "403", "404", "429",
        "额度", "余额", "配额", "限流", "不可用", "不存在", "没有权限",
        "quota", "insufficient", "balance", "rate limit", "unavailable",
        "model_not_found", "does not exist", "invalid api key", "unauthorized", "forbidden",
    ];
    KEYS.iter().any(|k| m.contains(k))
}

pub fn build_system_prompt(mode: &str, style: &Style, source_lang: &str, target_lang: &str) -> String {
    if mode == "polish" {
        format!(
            "你是一位资深的文本润色专家。当前任务采用「{name}」风格。\n\n\
             风格要求：\n{style}\n\n\
             输出规则：\n\
             1. 保持原文语言不变（中文仍为中文，英文仍为英文），不要翻译成其他语言。\n\
             2. 保持原意与事实信息不变，不增删实质内容。\n\
             3. 只输出润色后的正文，不要输出任何解释、修改说明、前后对比或引号。\n\
             4. 保留原文的段落划分、列表编号与格式结构。\n\
             5. 专有名词、缩略语、代码、公式、编号与数字保持准确。",
            name = style.name,
            style = style.polish_prompt
        )
    } else {
        let src = if source_lang == "auto" || source_lang.is_empty() {
            "自动检测源语言".to_string()
        } else {
            format!("{}（{}）", prompt_name(source_lang), source_lang)
        };
        let tgt = if target_lang == "auto" || target_lang.is_empty() {
            auto_target_rule().0
        } else {
            format!("{}（{}）", prompt_name(target_lang), target_lang)
        };
        format!(
            "你是一位精通多学科的专业翻译引擎。当前任务采用「{name}」风格。\n\n\
             风格要求：\n{style}\n\n\
             翻译方向：{src} → {tgt}。\n\n\
             输出规则：\n\
             1. 只输出译文正文，不要输出任何解释、前言、结语、Markdown 代码块或引号。\n\
             2. 严格保留原文的段落划分、列表编号、缩进与换行结构，不增删内容。\n\
             3. 专有名词、缩略语、代码、公式、文件名、URL 与数字保持准确，必要时保留原文。\n\
             4. 译文自然地道，符合目标语言的母语表达习惯。",
            name = style.name,
            style = style.translate_prompt,
            src = src,
            tgt = tgt
        )
    }
}

pub fn build_user_prompt(mode: &str, text: &str) -> String {
    let action = if mode == "polish" { "请润色以下文本" } else { "请翻译以下文本" };
    format!("{action}：\n\n<text>\n{text}\n</text>")
}

fn is_cjk(c: char) -> bool {
    let u = c as u32;
    (0x4E00..=0x9FFF).contains(&u) || (0x3400..=0x4DBF).contains(&u) || (0x3040..=0x30FF).contains(&u) || (0xAC00..=0xD7AF).contains(&u)
}

/// 输入是否为单个词语或短语：没有句子标点、长度很短。
/// 拉丁文字最多两个词（如 "New York"），中日韩文字最多六个字。
pub fn is_single_word(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 20 {
        return false;
    }
    if t.chars().any(|c| {
        matches!(c, '\n' | '\r' | '。' | '！' | '？' | '；' | '，' | '、' | '.' | '!' | '?' | ';' | ',' | '：' | ':')
    }) {
        return false;
    }
    if t.split_whitespace().count() > 2 {
        return false;
    }
    let cjk = t.chars().filter(|c| is_cjk(*c)).count();
    if cjk > 0 {
        return cjk <= 6;
    }
    t.chars().any(|c| c.is_alphabetic())
}

/// 单个词语的词典式释义提示词：第一行首选译名，随后按词性分组列出多种含义，最后例句。
/// 词性名称与释义必须全部使用目标语言（即「源语言 → 目标语言」词典的词条形式）；
/// 目标语言为「自动」时先按系统语言规则解析成明确的目标语言，再写入提示词。
pub fn build_word_system_prompt(style: &Style, source_lang: &str, target_lang: &str, text: &str) -> String {
    let src = if source_lang == "auto" || source_lang.is_empty() {
        "自动检测源语言".to_string()
    } else {
        format!("{}（{}）", prompt_name(source_lang), source_lang)
    };
    let target_code = resolve_target(text, target_lang);
    let tgt_name = prompt_name(target_code);
    let tgt = format!("{}（{}）", tgt_name, target_code);
    // 用具体示例固定「目标语言词典」的形式：英译中给中文词条，中译英给英文词条
    let example = match target_code {
        "zh" => "\n示例（源语言英语、目标语言中文，输入 bank 时）：\n银行\n\n名词：① 银行；② 河岸；③ 堤岸\n动词：① 把…存入银行；② 依靠，指望\n例：I went to the bank. → 我去了银行。\n",
        "en" => "\n示例（源语言中文、目标语言英语，输入「银行」时）：\nbank\n\nnoun: ① a financial institution that accepts deposits and lends money; ② the land along the side of a river\n例：我去银行取钱。 → I went to the bank to withdraw money.\n",
        _ => "",
    };
    format!(
        "你是一位专业词典编纂者。用户输入的是单个词语或短语，请按「源语言 → 目标语言」双语词典的词条形式给出释义，而不是只给一个译名。\n\n\
         翻译方向：{src} → {tgt}。\n\
         最重要的语言要求：整条词条的词性名称，以及每个词性下的所有释义，都必须使用目标语言（{tgt_name}）书写，不得用源语言书写释义。只有两种情况可以使用源语言：① 例句中「→」左侧的原文；② 确有必要说明词形变化、专有名词或无法翻译的术语时，用括号附注（例如英译中时注明「went 是 go 的过去式」）。\n\
         也就是说：英译中要输出中文词典式的释义（中文词性名 + 中文释义）；中译英要输出英文词典式的释义（如 noun: … 的英文词性名 + 英文释义），而不是用中文解释中文。\n\
         风格：{name}。若该词语在「{name}」所指的领域有专门含义，请优先列出并注明领域（领域名称同样使用目标语言）。\n\n\
         输出规则：\n\
         1. 第一行只给出目标语言中最常用、最贴切的一个译名，不加引号、标签或句末标点。\n\
         2. 空一行后，只按词性分组：该词在源语言中有哪几种词性就写几行，每行一种词性；行首用目标语言的词性名称，后接冒号（目标语言为中文用「名词：」「形容词：」「动词：」等，目标语言为英语用 noun:、verb:、adjective: 等）；然后在该词性下用分号分隔列出多种含义，每种含义前加序号，释义文字必须用目标语言书写。\n\
         3. 不要为单词没有的词性编造分组，也不要把不同词性混在同一行；每个词性一般给出 2–4 种含义，按常用程度排序。\n\
         4. 最后给出一到两个简短例句，格式为「例：原文 → 译文」；原文保留源语言，译文使用目标语言。\n\
         5. 专有名词、缩写、代码、公式与数字保持准确。\n\
         6. 只输出上述内容，不要输出前言、结语或 Markdown 标记。\n{example}",
        src = src,
        tgt = tgt,
        tgt_name = tgt_name,
        name = style.name,
        example = example
    )
}
pub fn build_word_user_prompt(text: &str) -> String {
    format!("请给出以下词语的详细释义：\n\n<text>\n{text}\n</text>")
}

/// 构造 Qwen-MT 的请求内容：返回 (源语言, 目标语言, 用户消息内容)。
/// - 源语言 / 目标语言使用文档要求的英文全称，「自动」时交给模型识别或按系统语言规则决定；
/// - 消息只能有一条 user 消息，内容为待翻译文本；非「通用」风格的要求作为自定义提示词放在原文之前。
pub fn build_qwen_mt(text: &str, style: &Style, source_lang: &str, target_lang: &str) -> (String, String, String) {
    let content = if style.id != "general" && !style.translate_prompt.trim().is_empty() {
        format!("请遵循以下翻译要求：\n{}\n\n{text}", style.translate_prompt.trim())
    } else {
        text.to_string()
    };
    (
        qwen_mt_source(source_lang).to_string(),
        qwen_mt_target(text, target_lang).to_string(),
        content,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_normalization() {
        // DeepSeek 官方端点不带 /v1；手填的 /v1 形式仍然兼容
        assert_eq!(normalize_endpoint("https://api.deepseek.com"), "https://api.deepseek.com/chat/completions");
        assert_eq!(normalize_endpoint("https://api.deepseek.com/v1/"), "https://api.deepseek.com/v1/chat/completions");
        assert_eq!(normalize_endpoint("https://api.openai.com"), "https://api.openai.com/v1/chat/completions");
        assert_eq!(normalize_endpoint("http://127.0.0.1:11434/v1"), "http://127.0.0.1:11434/v1/chat/completions");
        assert_eq!(
            normalize_endpoint("https://open.bigmodel.cn/api/paas/v4"),
            "https://open.bigmodel.cn/api/paas/v4/chat/completions"
        );
        assert_eq!(normalize_endpoint("https://x.dev/v1/chat/completions"), "https://x.dev/v1/chat/completions");
        // MiniMax 开放平台（国内 api.minimax.cn / 国际 api.minimax.io）都是 OpenAI 兼容的 /v1 端点
        assert_eq!(normalize_endpoint("https://api.minimax.cn/v1"), "https://api.minimax.cn/v1/chat/completions");
        assert_eq!(normalize_endpoint("https://api.minimax.io/v1"), "https://api.minimax.io/v1/chat/completions");
    }

    #[test]
    fn sse_parsing() {
        assert_eq!(
            parse_sse_line("data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}").unwrap(),
            Some("你好".to_string())
        );
        assert_eq!(parse_sse_line("data: [DONE]").unwrap(), None);
        assert_eq!(parse_sse_line(": keep-alive").unwrap(), None);
        assert_eq!(parse_sse_line("event: message").unwrap(), None);
        assert!(parse_sse_line("data: {\"error\":{\"message\":\"boom\"}}").is_err());
    }

    #[test]
    fn non_stream_body_extraction() {
        let v: Value = serde_json::from_str("{\"choices\":[{\"message\":{\"content\":\"OK\"}}]}").unwrap();
        assert_eq!(extract_delta(&v), Some("OK".to_string()));
    }

    #[test]
    fn prompts_carry_style_and_languages() {
        let style = crate::styles::resolve(&[], "3gpp");
        let sys = build_system_prompt("translate", &style, "auto", "zh");
        assert!(sys.contains("3GPP"));
        assert!(sys.contains("shall"));
        assert!(sys.contains("简体中文"));
        let polish = build_system_prompt("polish", &style, "auto", "zh");
        assert!(polish.contains("保持原文语言不变"));
        let user = build_user_prompt("polish", "hello");
        assert!(user.contains("请润色以下文本"));
        assert!(user.contains("hello"));
    }

    #[test]
    fn qwen_mt_request_matches_documented_input() {
        let style = crate::styles::resolve(&[], "general");
        let (source, target, content) = build_qwen_mt("我看到这个视频后没有笑", &style, "auto", "en");
        assert_eq!(source, "auto");
        assert_eq!(target, "English");
        assert_eq!(content, "我看到这个视频后没有笑");

        let req = ChatRequest {
            base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1".into(),
            api_key: "sk-test".into(),
            model: "qwen-mt-flash".into(),
            temperature: 0.3,
            kind: RequestKind::QwenMt { text: content, source_lang: source, target_lang: target },
        };
        let body = req.body(true);
        // 只有一条 user 消息，没有 system 消息
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[0]["content"], "我看到这个视频后没有笑");
        assert!(body.get("translation_options").is_some());
        assert_eq!(body["translation_options"]["source_lang"], "auto");
        assert_eq!(body["translation_options"]["target_lang"], "English");
        assert_eq!(body["stream"], true);
        assert!(!req.cumulative_stream());
        // 测试连接也不带 max_tokens 等对话接口参数
        let probe = req.probe_body();
        assert_eq!(probe["stream"], false);
        assert!(probe.get("max_tokens").is_none());
    }

    #[test]
    fn qwen_mt_plus_streams_cumulatively() {
        let req = ChatRequest {
            base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1".into(),
            api_key: String::new(),
            model: "qwen-mt-plus".into(),
            temperature: 0.3,
            kind: RequestKind::QwenMt { text: "你好".into(), source_lang: "auto".into(), target_lang: "English".into() },
        };
        assert!(req.cumulative_stream());
        // 文档示例：I / I didn / I didn't laugh … 每次返回已生成的完整序列
        let mut joiner = StreamJoiner::new(true);
        assert_eq!(joiner.push("I"), "I");
        assert_eq!(joiner.push("I didn"), " didn");
        assert_eq!(joiner.push("I didn't laugh"), "'t laugh");
        assert_eq!(joiner.text(), "I didn't laugh");

        // 增量式模型：分片直接追加
        let mut inc = StreamJoiner::new(false);
        assert_eq!(inc.push("I"), "I");
        assert_eq!(inc.push(" didn"), " didn");
        assert_eq!(inc.into_text(), "I didn");
    }

    #[test]
    fn qwen_mt_style_goes_into_the_user_message() {
        let style = crate::styles::resolve(&[], "3gpp");
        let (_, target, content) = build_qwen_mt("The UE shall support", &style, "en", "zh");
        assert!(content.starts_with("请遵循以下翻译要求："));
        assert!(content.contains("3GPP"));
        assert!(content.ends_with("The UE shall support"));
        assert_eq!(target, "Chinese");
    }

    #[test]
    fn single_word_detection() {
        assert!(is_single_word("bank"));
        assert!(is_single_word("  run  "));
        assert!(is_single_word("New York"));
        assert!(is_single_word("PDU session"));
        assert!(is_single_word("意思"));
        assert!(is_single_word("量子纠缠"));
        assert!(!is_single_word("How are you"));
        assert!(!is_single_word("今天天气很好，我们去公园吧。"));
        assert!(!is_single_word("This is a sentence."));
        assert!(!is_single_word(""));
        assert!(!is_single_word("12345"));
        assert!(!is_single_word("The UE shall support the PDU session establishment procedure."));
    }

    #[test]
    fn word_prompt_asks_for_multiple_senses() {
        let style = crate::styles::resolve(&[], "general");
        let sys = build_word_system_prompt(&style, "auto", "zh", "bank");
        assert!(sys.contains("词典"));
        assert!(sys.contains("多种含义"));
        assert!(sys.contains("只按词性分组"));
        assert!(sys.contains("不要把不同词性混在同一行"));
        assert!(sys.contains("例：原文 → 译文"));
        assert!(sys.contains("简体中文（zh）"));
        let user = build_word_user_prompt("bank");
        assert!(user.contains("详细释义"));
        assert!(user.contains("bank"));
    }

    #[test]
    fn word_definitions_are_written_in_the_target_language() {
        let style = crate::styles::resolve(&[], "general");

        // 英译中：词性名称与释义必须是中文词典形式，并带有中文示例
        let zh = build_word_system_prompt(&style, "auto", "zh", "bank");
        assert!(zh.contains("必须使用目标语言（简体中文）书写"));
        assert!(zh.contains("不得用源语言书写释义"));
        assert!(zh.contains("名词：① 银行；② 河岸"));
        assert!(zh.contains("went 是 go 的过去式"));
        // 中文目标的示例是中文词条，不出现英文词性示例行
        assert!(!zh.contains("noun: ①"));
        assert!(!zh.contains("英语（en）"));

        // 中译英：输出英文词典形式（英文词性名 + 英文释义），而不是中译中
        let en = build_word_system_prompt(&style, "auto", "en", "银行");
        assert!(en.contains("英语（en）"));
        assert!(en.contains("noun: ① a financial institution"));
        assert!(en.contains("中译英要输出英文词典式的释义"));
        assert!(!en.contains("名词：① 银行"));

        // 目标语言为「自动」时先解析成明确语言：原文像系统语言 → 英语，否则 → 系统语言
        let auto_zh_word = build_word_system_prompt(&style, "auto", "auto", "银行");
        let auto_en_word = build_word_system_prompt(&style, "auto", "auto", "bank");
        let sys = crate::langs::system_lang_code().unwrap_or("zh");
        if sys == "zh" {
            assert!(auto_zh_word.contains("英语（en）"));
            assert!(auto_en_word.contains("简体中文（zh）"));
        }
    }

    #[test]
    fn detects_unavailable_or_exhausted_models() {
        // 额度用完 / 限流 / 鉴权失败 / 模型不存在 / 服务不可用：都应当换下一个模型
        assert!(is_model_unavailable("请求过于频繁或额度不足（429），请稍后再试"));
        assert!(is_model_unavailable("API Key 无效或没有权限（401/403），请在设置中检查密钥"));
        assert!(is_model_unavailable("接口或模型不存在（404），请检查 Base URL 与模型名称"));
        assert!(is_model_unavailable("模型服务暂时不可用（5xx），请稍后重试"));
        assert!(is_model_unavailable("insufficient_quota: You exceeded your current quota"));
        assert!(is_model_unavailable("model_not_found: the model does not exist"));
        // 普通错误不触发切换
        assert!(!is_model_unavailable("请输入要处理的文本"));
        assert!(!is_model_unavailable("读取模型输出中断：connection reset"));
        assert!(!is_model_unavailable("无法连接到模型服务，请检查网络与 Base URL"));
    }

    #[test]
    fn target_auto_follows_source_language() {
        let style = crate::styles::resolve(&[], "general");
        let sys = build_system_prompt("translate", &style, "auto", "auto");
        let rule = auto_target_rule().0;
        assert!(sys.contains(&rule));
        assert!(!sys.contains("简体中文（zh）"));
        let fixed = build_system_prompt("translate", &style, "auto", "ja");
        assert!(fixed.contains("日语（ja）"));
        assert!(!fixed.contains("若原文是中文"));
    }
}
