use serde::Serialize;
use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

#[derive(Serialize, Clone, Debug)]
pub struct Lang {
    pub code: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub prompt: &'static str,
    /// Qwen-MT 等接口要求的英文全称
    pub en: &'static str,
}

pub const LANGS: &[Lang] = &[
    Lang { code: "auto", name: "自动检测", short: "自动", prompt: "自动检测", en: "auto" },
    Lang { code: "zh", name: "中文（简体）", short: "中文", prompt: "简体中文", en: "Chinese" },
    Lang { code: "zh-TW", name: "中文（繁体）", short: "繁体中文", prompt: "繁体中文", en: "Traditional Chinese" },
    Lang { code: "en", name: "English", short: "英文", prompt: "英语", en: "English" },
    Lang { code: "ja", name: "日本語", short: "日文", prompt: "日语", en: "Japanese" },
    Lang { code: "ko", name: "한국어", short: "韩文", prompt: "韩语", en: "Korean" },
    Lang { code: "fr", name: "Français", short: "法文", prompt: "法语", en: "French" },
    Lang { code: "de", name: "Deutsch", short: "德文", prompt: "德语", en: "German" },
    Lang { code: "es", name: "Español", short: "西文", prompt: "西班牙语", en: "Spanish" },
    Lang { code: "ru", name: "Русский", short: "俄文", prompt: "俄语", en: "Russian" },
    Lang { code: "pt", name: "Português", short: "葡文", prompt: "葡萄牙语", en: "Portuguese" },
    Lang { code: "it", name: "Italiano", short: "意文", prompt: "意大利语", en: "Italian" },
    Lang { code: "nl", name: "Nederlands", short: "荷文", prompt: "荷兰语", en: "Dutch" },
    Lang { code: "tr", name: "Türkçe", short: "土文", prompt: "土耳其语", en: "Turkish" },
    Lang { code: "ar", name: "العربية", short: "阿文", prompt: "阿拉伯语", en: "Arabic" },
    Lang { code: "vi", name: "Tiếng Việt", short: "越文", prompt: "越南语", en: "Vietnamese" },
    Lang { code: "th", name: "ไทย", short: "泰文", prompt: "泰语", en: "Thai" },
    Lang { code: "id", name: "Bahasa Indonesia", short: "印尼文", prompt: "印度尼西亚语", en: "Indonesian" },
    Lang { code: "pl", name: "Polski", short: "波兰文", prompt: "波兰语", en: "Polish" },
    Lang { code: "hi", name: "हिन्दी", short: "印地文", prompt: "印地语", en: "Hindi" },
];

pub fn all() -> Vec<Lang> {
    LANGS.to_vec()
}

fn find(code: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.code == code)
}

pub fn prompt_name(code: &str) -> &'static str {
    find(code).map(|l| l.prompt).unwrap_or("自动检测")
}

fn short_name(code: &str) -> &'static str {
    find(code).map(|l| l.short).unwrap_or("自动")
}

/// 语言代码对应的英文全称（Qwen-MT 的 source_lang / target_lang 取值）
pub fn en_name(code: &str) -> &'static str {
    find(code).map(|l| l.en).unwrap_or("auto")
}

/// Windows 显示语言（系统语言）的区域名，例如 zh-CN、en-US
pub fn system_locale() -> String {
    unsafe {
        let lcid = GetUserDefaultUILanguage() as u32;
        let mut buf = [0u16; 85];
        let len = LCIDToLocaleName(lcid, Some(&mut buf), 0);
        if len <= 1 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..(len as usize - 1)])
    }
}

/// 系统语言对应的内置语言代码；不在内置列表中时返回 None
pub fn system_lang_code() -> Option<&'static str> {
    let loc = system_locale().to_lowercase();
    let base = loc.split('-').next().unwrap_or("");
    Some(match base {
        "zh" => {
            if loc.contains("tw") || loc.contains("hk") || loc.contains("mo") {
                "zh-TW"
            } else {
                "zh"
            }
        }
        "en" => "en",
        "ja" => "ja",
        "ko" => "ko",
        "fr" => "fr",
        "de" => "de",
        "es" => "es",
        "ru" => "ru",
        "pt" => "pt",
        "it" => "it",
        "nl" => "nl",
        "tr" => "tr",
        "ar" => "ar",
        "vi" => "vi",
        "th" => "th",
        "id" => "id",
        "pl" => "pl",
        "hi" => "hi",
        _ => return None,
    })
}

/// 目标语言为「自动」时的规则：原文不是系统语言 → 译为系统语言；原文是系统语言 → 译为英语。
/// 返回 (写进提示词的方向说明, 界面上的简短标签)。
pub fn build_auto_rule(code: Option<&str>, locale: &str) -> (String, String) {
    let (prompt, short) = match code {
        Some(c) => (prompt_name(c).to_string(), short_name(c).to_string()),
        None => {
            let name = if locale.is_empty() {
                "简体中文".to_string()
            } else {
                format!("系统语言（{locale}）")
            };
            (name.clone(), name)
        }
    };
    // 系统语言本身是英语时，「译为英语」等于不翻译，反向改为简体中文
    let english_system = code == Some("en");
    let reverse_prompt = if english_system { "简体中文" } else { "英语" };
    let reverse_short = if english_system { "中文" } else { "英文" };
    (
        format!("自动判断：若原文不是{prompt}，则翻译为{prompt}；若原文是{prompt}，则翻译为{reverse_prompt}"),
        format!("自动：非{short}→{short} / {short}→{reverse_short}"),
    )
}

pub fn auto_target_rule() -> (String, String) {
    build_auto_rule(system_lang_code(), &system_locale())
}

fn in_range(c: char, a: u32, b: u32) -> bool {
    (a..=b).contains(&(c as u32))
}

/// 粗略判断文本是否主要使用某种语言的文字（只看文字系统，不做语义判断）。
/// 拉丁字母语言之间无法区分，一律视为「像」。
pub fn looks_like(text: &str, code: &str) -> bool {
    let mut total = 0usize;
    let mut hit = 0usize;
    let mut kana = 0usize;
    for c in text.chars() {
        if c.is_whitespace() || !c.is_alphanumeric() {
            continue;
        }
        total += 1;
        let han = in_range(c, 0x4E00, 0x9FFF) || in_range(c, 0x3400, 0x4DBF);
        let is_kana = in_range(c, 0x3040, 0x30FF);
        let matched = match code {
            "zh" | "zh-TW" => han,
            "ja" => han || is_kana,
            "ko" => in_range(c, 0xAC00, 0xD7AF) || in_range(c, 0x1100, 0x11FF),
            "ru" => in_range(c, 0x0400, 0x04FF),
            "ar" => in_range(c, 0x0600, 0x06FF),
            "th" => in_range(c, 0x0E00, 0x0E7F),
            "hi" => in_range(c, 0x0900, 0x097F),
            _ => c.is_ascii_alphabetic() || in_range(c, 0x00C0, 0x024F),
        };
        if is_kana {
            kana += 1;
        }
        if matched {
            hit += 1;
        }
    }
    if total == 0 {
        return false;
    }
    // 纯汉字文本更可能是中文，不算日语
    if code == "ja" && kana == 0 {
        return false;
    }
    hit * 10 >= total * 4
}

/// Qwen-MT 的源语言：显式选择时给出英文全称，否则交给模型自动识别
pub fn qwen_mt_source(source_lang: &str) -> &'static str {
    if source_lang == "auto" || source_lang.is_empty() {
        "auto"
    } else {
        en_name(source_lang)
    }
}

/// 解析出明确的目标语言代码：显式选择时原样返回；「自动」时按系统语言规则决定
/// （原文是系统语言 → 英语；否则 → 系统语言）。单词释义与 Qwen-MT 都用它消除「自动」的歧义。
pub fn resolve_target(text: &str, target_lang: &str) -> &'static str {
    if target_lang != "auto" && !target_lang.is_empty() {
        if let Some(l) = find(target_lang) {
            return l.code;
        }
    }
    let sys = system_lang_code().unwrap_or("zh");
    if looks_like(text, sys) {
        "en"
    } else {
        sys
    }
}

/// Qwen-MT 的目标语言：返回目标语言代码对应的英文全称（如 Chinese、English）
pub fn qwen_mt_target(text: &str, target_lang: &str) -> &'static str {
    en_name(resolve_target(text, target_lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_rule_uses_system_language() {
        let (rule, label) = build_auto_rule(Some("zh"), "zh-CN");
        assert_eq!(
            rule,
            "自动判断：若原文不是简体中文，则翻译为简体中文；若原文是简体中文，则翻译为英语"
        );
        assert_eq!(label, "自动：非中文→中文 / 中文→英文");
    }

    #[test]
    fn auto_rule_handles_english_system() {
        let (rule, label) = build_auto_rule(Some("en"), "en-US");
        assert!(rule.contains("若原文是英语，则翻译为简体中文"));
        assert_eq!(label, "自动：非英文→英文 / 英文→中文");
    }

    #[test]
    fn auto_rule_falls_back_to_locale() {
        let (rule, label) = build_auto_rule(None, "sv-SE");
        assert!(rule.contains("系统语言（sv-SE）"));
        assert!(label.contains("系统语言（sv-SE）"));
    }

    #[test]
    fn system_locale_is_readable() {
        // 只要求接口可调用且返回合法字符串，具体取值随机器而变
        let (rule, label) = auto_target_rule();
        println!("system locale = {:?}", system_locale());
        println!("system lang code = {:?}", system_lang_code());
        println!("auto rule = {rule}");
        println!("auto label = {label}");
    }

    #[test]
    fn qwen_mt_language_names_match_docs() {
        assert_eq!(en_name("zh"), "Chinese");
        assert_eq!(en_name("zh-TW"), "Traditional Chinese");
        assert_eq!(en_name("id"), "Indonesian");
        assert_eq!(en_name("auto"), "auto");
        assert_eq!(qwen_mt_source("ja"), "Japanese");
        assert_eq!(qwen_mt_source("auto"), "auto");
        assert_eq!(qwen_mt_target("任何文本", "fr"), "French");
    }

    #[test]
    fn explicit_target_resolution() {
        assert_eq!(resolve_target("bank", "ja"), "ja");
        assert_eq!(resolve_target("bank", "zh-TW"), "zh-TW");
        // 自动：原文像系统语言 → 英语；否则 → 系统语言
        let sys = system_lang_code().unwrap_or("zh");
        assert_eq!(resolve_target("hello world", "auto"), if sys == "en" { "zh" } else { sys });
        assert_eq!(resolve_target("你好世界", "auto"), if sys == "zh" { "en" } else { sys });
    }

    #[test]
    fn script_detection() {
        assert!(looks_like("这是一段中文文本，用于测试。", "zh"));
        assert!(!looks_like("This is an English sentence.", "zh"));
        assert!(looks_like("This is an English sentence.", "en"));
        assert!(!looks_like("这是一段中文文本", "en"));
        assert!(looks_like("これは日本語の文章です", "ja"));
        assert!(!looks_like("这是一段中文文本", "ja"));
        assert!(looks_like("이것은 한국어 문장입니다", "ko"));
        assert!(looks_like("Это русский текст", "ru"));
        assert!(looks_like("هذه جملة عربية", "ar"));
        assert!(looks_like("Đây là một câu tiếng Việt", "vi"));
        assert!(!looks_like("12345 ... !!!", "zh"));
    }

    #[test]
    fn qwen_mt_auto_target_follows_system_language() {
        let sys = system_lang_code().unwrap_or("zh");
        let other = if sys == "en" { "zh" } else { "en" };
        let sample = if other == "zh" { "这是一段中文文本，用于测试。" } else { "This is an English sentence." };
        // 原文是系统语言 → 英语；否则 → 系统语言
        if looks_like(sample, sys) {
            assert_eq!(qwen_mt_target(sample, "auto"), "English");
        } else {
            assert_eq!(qwen_mt_target(sample, "auto"), en_name(sys));
        }
    }
}
