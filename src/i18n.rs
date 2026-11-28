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

pub(crate) fn messages() -> &'static Messages {
    select_messages(&crate::platform::preferred_languages())
}

fn select_messages(locales: &[impl AsRef<str>]) -> &'static Messages {
    for locale in locales
        .iter()
        .filter_map(|tag| Locale::parse(tag.as_ref()))
    {
        if locale.language.eq_ignore_ascii_case("en") {
            return &EN;
        }
        if !locale.language.eq_ignore_ascii_case("zh") {
            continue;
        }
        match (locale.script, locale.region) {
            (Some(script), _) if script.eq_ignore_ascii_case("Hans") => return &ZH_HANS,
            (Some(script), _) if script.eq_ignore_ascii_case("Hant") => return &ZH_HANT,
            (None, None) => return &ZH_HANS,
            (None, Some(region)) if region.eq_ignore_ascii_case("CN") => return &ZH_HANS,
            (None, Some(region))
                if ["TW", "HK", "MO"]
                    .iter()
                    .any(|r| region.eq_ignore_ascii_case(r)) =>
            {
                return &ZH_HANT;
            }
            _ => continue,
        }
    }
    &EN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_first_supported_language() {
        assert_eq!(
            select_messages(&["fr-FR", "zh-CN", "en"]).java_required,
            ZH_HANS.java_required
        );
        assert_eq!(
            select_messages(&["en-GB", "zh-CN"]).java_required,
            EN.java_required
        );
        assert_eq!(
            select_messages(&["ZH-hANS-tw"]).java_required,
            ZH_HANS.java_required
        );
    }

    #[test]
    fn defaults_bare_chinese_to_simplified_chinese() {
        assert_eq!(
            select_messages(&["zh", "en"]).java_required,
            ZH_HANS.java_required
        );
    }

    #[test]
    fn selects_traditional_chinese_by_script_or_region() {
        for tag in ["zh-Hant", "ZH-hAnT-CN", "zh-TW", "zh-HK", "zh-MO"] {
            assert_eq!(
                select_messages(&["fr", tag, "en"]).java_required,
                ZH_HANT.java_required
            );
        }
    }

    #[test]
    fn falls_back_to_english() {
        let empty: &[&str] = &[];
        assert_eq!(select_messages(empty).java_required, EN.java_required);
        assert_eq!(
            select_messages(&["ja-JP", "fr"]).java_required,
            EN.java_required
        );
        assert_eq!(
            select_messages(&["zh-Latn-TW", "en"]).java_required,
            EN.java_required
        );
    }
}
