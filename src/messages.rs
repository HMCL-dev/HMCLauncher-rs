use crate::locale::Locale;

pub(crate) struct Messages {
    pub(crate) self_path_error: &'static str,
    pub(crate) invalid_java_home: &'static str,
    pub(crate) java_required: &'static str,
    pub(crate) download_java_prompt: &'static str,
}

pub(crate) const EN: Messages = Messages {
    self_path_error: "Failed to get the exe path.",
    invalid_java_home: "The Java path specified by HMCL_JAVA_HOME is invalid. Please update it to a valid Java installation path or remove this environment variable.",
    java_required: "HMCL requires Java 17 or later to run.",
    download_java_prompt: "Click 'OK' to start downloading Java.\nPlease restart HMCL after installing Java.",
};

pub(crate) const ZH_HANS: Messages = Messages {
    self_path_error: "获取程序路径失败。",
    invalid_java_home: "HMCL_JAVA_HOME 所指向的 Java 路径无效，请更新或删除该变量。\n",
    java_required: "HMCL 需要 Java 17 或更高版本才能运行。",
    download_java_prompt: "点击“确定”开始下载 Java。\n请在安装 Java 完成后重新启动 HMCL。",
};

pub(crate) const ZH_HANT: Messages = Messages {
    self_path_error: "無法取得啟動器的路徑。",
    invalid_java_home: "HMCL_JAVA_HOME 指定的 Java 路徑無效。請將此環境變數設為有效的 Java 安裝路徑，或移除此變數。",
    java_required: "HMCL 需要 Java 17 或更新版本才能執行。",
    download_java_prompt: "按一下「確定」即可開始下載 Java。\n安裝完成後，請重新啟動 HMCL。",
};

pub(crate) fn current() -> &'static Messages {
    select_messages(&Locale::preferred())
}

fn select_messages(locales: &[Locale]) -> &'static Messages {
    for locale in locales {
        match (locale.language(), locale.script(), locale.region()) {
            ("en", _, _) => return &EN,
            ("zh" | "cmn", Some("Hans"), _) => return &ZH_HANS,
            ("zh" | "cmn", Some("Hant"), _) => return &ZH_HANT,
            ("zh" | "cmn", None, Some("TW" | "HK" | "MO")) => return &ZH_HANT,
            ("zh" | "cmn", _, _) => return &ZH_HANS,
            _ => continue,
        }
    }
    &EN
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages_for_tags<const N: usize>(tags: [&str; N]) -> &'static Messages {
        select_messages(&tags.map(|tag| Locale::parse(tag).unwrap()))
    }

    #[test]
    fn uses_the_first_supported_language() {
        assert_eq!(
            messages_for_tags(["fr-FR", "zh-CN", "en"]).java_required,
            ZH_HANS.java_required
        );
        assert_eq!(
            messages_for_tags(["en-GB", "zh-CN"]).java_required,
            EN.java_required
        );
        assert_eq!(
            messages_for_tags(["ZH-hANS-tw"]).java_required,
            ZH_HANS.java_required
        );
    }

    #[test]
    fn defaults_chinese_to_simplified_chinese() {
        for tag in ["zh", "zh-SG"] {
            assert_eq!(
                messages_for_tags([tag, "en"]).java_required,
                ZH_HANS.java_required
            );
        }
    }

    #[test]
    fn selects_traditional_chinese_by_script_or_region() {
        for tag in ["zh-Hant", "ZH-hAnT-CN", "zh-TW", "zh-HK", "zh-MO", "zH-hK"] {
            assert_eq!(
                messages_for_tags(["fr", tag, "en"]).java_required,
                ZH_HANT.java_required
            );
        }
    }

    #[test]
    fn falls_back_to_english() {
        assert_eq!(select_messages(&[]).java_required, EN.java_required);
        assert_eq!(
            messages_for_tags(["ja-JP", "fr"]).java_required,
            EN.java_required
        );
    }
}
