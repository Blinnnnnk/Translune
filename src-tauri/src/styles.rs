use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    pub translate_prompt: String,
    pub polish_prompt: String,
    pub builtin: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            id: "custom".into(),
            name: "自定义风格".into(),
            icon: "✦".into(),
            description: String::new(),
            translate_prompt: String::new(),
            polish_prompt: String::new(),
            builtin: false,
        }
    }
}

fn s(
    id: &str,
    name: &str,
    icon: &str,
    description: &str,
    translate_prompt: &str,
    polish_prompt: &str,
) -> Style {
    Style {
        id: id.into(),
        name: name.into(),
        icon: icon.into(),
        description: description.into(),
        translate_prompt: translate_prompt.into(),
        polish_prompt: polish_prompt.into(),
        builtin: true,
    }
}

pub fn builtin_styles() -> Vec<Style> {
    vec![
        s(
            "general",
            "通用",
            "✨",
            "准确、自然、流畅，适合日常与工作场景",
            "追求准确、自然、流畅，读起来像母语者写出的文字。避免生硬的逐字直译；必要时调整语序与句式，使之符合目标语言的表达习惯。语气与原文保持一致。",
            "在不改变原意的前提下改善用词、语法、流畅度与逻辑衔接，使表达更准确、清晰、得体。",
        ),
        s(
            "letter",
            "书信",
            "✉️",
            "正式书信：称谓、敬语、落款得体",
            "按正式书信规范翻译：保留称谓、问候语、正文、结尾敬语与落款的完整结构；使用得体的敬语与谦辞，语气礼貌诚恳，符合目标语言的书信礼仪。",
            "按正式书信规范润色：称谓得体、措辞礼貌、语气诚恳；保持称呼、正文、结尾敬语与落款的完整结构；避免口语化与网络用语。",
        ),
        s(
            "paper",
            "科研论文",
            "🎓",
            "学术论文：术语统一、表达严谨、逻辑清晰",
            "按学术论文规范翻译：术语准确且前后统一，使用严谨的学术表达；避免口语、歧义与过度直译；保留参考文献编号、图表编号、公式、符号与单位。",
            "按学术论文规范润色：提升学术性与严谨性，消除口语化、歧义与冗余；优化句间逻辑与段落衔接；术语前后一致；保留公式、图表编号、引用标记与单位。",
        ),
        s(
            "3gpp",
            "3GPP 提案",
            "📡",
            "3GPP TR/TS 贡献文稿：标准术语与规范性用语",
            "按 3GPP 技术提案（TR/TS 贡献文稿）规范翻译：严格使用标准化术语与缩略语，如 UE、gNB、eNB、NG-RAN、5GC、AMF、UPF、SMF、PDU session、RRC、NAS、SDAP、QoS、NR、MR-DC 等，缩略语保持原文不译（必要时首次出现给出中文释义）；保留条款编号（如 5.3.2.1）、图/表编号、参考文献编号以及 ASN.1 与信令字段名；规范性用语 shall 对应“应”，may 对应“可以”，should 对应“宜”；句式采用技术规范的无歧义陈述，避免修辞与口语。",
            "按 3GPP 技术提案（TR/TS 贡献文稿）规范润色：采用标准化术语与缩略语（UE、gNB、NG-RAN、5GC、AMF、UPF、PDU session、RRC、NAS、QoS 等，缩略语保持原文）；使用规范性用语（shall 对应“应”，may 对应“可以”，should 对应“宜”）；保持条款层级编号、图表编号与引用标记不变；表述无歧义、可测试，避免主观形容词与口语。",
        ),
        s(
            "email",
            "商务邮件",
            "💼",
            "专业得体、简洁高效、行动项清晰",
            "按商务邮件礼仪翻译：语气专业得体、简洁高效；保留称呼、事由、行动项与落款结构；避免生硬与过度直译。",
            "按商务邮件礼仪润色：主题明确、语气专业礼貌、要点清晰、行动项突出；避免冗长与情绪化表达。",
        ),
        s(
            "techdoc",
            "技术文档",
            "🛠️",
            "术语统一、步骤清晰、保留代码与命令",
            "按技术文档规范翻译：术语准确统一，句式简洁明确；保留命令、代码、路径、配置项、参数名及其大小写；步骤与列表结构不变。",
            "按技术文档规范润色：表达精确、条理清晰、术语统一；保留命令、代码、路径、参数名与格式；使步骤更易执行。",
        ),
        s(
            "legal",
            "法律合同",
            "⚖️",
            "权责表述无歧义、条款结构完整",
            "按法律文书规范翻译：术语严谨，权利义务表述无歧义；shall/must 对应“应/必须”，may 对应“可”；保留条款编号、定义条款结构与各方名称。",
            "按法律文书规范润色：表述严谨、逻辑闭合，避免歧义与口语；保留条款编号与定义结构；权利义务与条件关系明确。",
        ),
        s(
            "casual",
            "口语社交",
            "💬",
            "自然、接地气，保留语气与情绪",
            "按日常口语与社交媒体语气翻译：自然、接地气；保留语气词与情绪色彩；不过度正式。",
            "按日常口语与社交媒体语气润色：表达自然、简洁、有感染力；保留原本的语气与情绪。",
        ),
    ]
}

/// 从生效的风格列表中取出指定风格；找不到时回退到列表首个风格或内置「通用」。
/// 留空的提示词回退到内置「通用」风格的提示词。
pub fn resolve(styles: &[Style], id: &str) -> Style {
    let builtins = builtin_styles();
    let general = builtins[0].clone();
    let mut style = styles
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .or_else(|| builtins.iter().find(|s| s.id == id).cloned())
        .unwrap_or_else(|| styles.first().cloned().unwrap_or_else(|| general.clone()));
    if style.translate_prompt.trim().is_empty() {
        style.translate_prompt = general.translate_prompt.clone();
    }
    if style.polish_prompt.trim().is_empty() {
        style.polish_prompt = general.polish_prompt.clone();
    }
    style
}
