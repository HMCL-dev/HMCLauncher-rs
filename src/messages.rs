use crate::locale::Locale;

/// Dialog text for one launcher translation.
pub(crate) struct Messages {
    /// Shown when the launcher cannot determine its executable path.
    pub(crate) self_path_error: &'static str,
    /// Shown when the bundled HMCL metadata is missing or unreadable.
    pub(crate) metadata_error: &'static str,
    /// Shown when `HMCL_JAVA_HOME` does not resolve to a Java executable.
    pub(crate) invalid_java_home: &'static str,
    /// Shown with the system error if Java could not start.
    pub(crate) java_start_error: &'static str,
    /// Shown with the exit code if Java terminates during HMCL startup.
    pub(crate) java_early_exit: fn(u32) -> String,
    /// Shown when the JVM options cannot be split into arguments.
    pub(crate) invalid_jvm_options: &'static str,
    /// Shown when no compatible Java was found.
    pub(crate) select_java_prompt: fn(u16) -> String,
    /// Shown when the selected executable fails validation.
    pub(crate) invalid_selected_java: &'static str,
    /// Label for choosing a Java executable.
    pub(crate) select_java: &'static str,
    /// Button that opens the Java download page in the user's browser.
    #[cfg(windows)]
    pub(crate) open_java_download_page: &'static str,
}

pub(crate) const EN: Messages = Messages {
    invalid_jvm_options: "Invalid HMCL_JAVA_OPTS: unmatched quote.",
    self_path_error: "Failed to get the exe path.",
    metadata_error: "HMCL could not start.\nThis file may be incomplete or damaged. Please download a fresh copy of HMCL.",
    invalid_java_home: "The Java path specified by HMCL_JAVA_HOME is invalid.\nPlease update it to a valid Java installation path or remove this environment variable.",
    java_start_error: "HMCL could not start.\nThe system could not run the Java executable.",
    java_early_exit: |code| {
        format!("HMCL could not start.\nJava exited with code {code} during startup.")
    },
    select_java_prompt: |major| {
        format!(
            "HMCL requires Java {major} or later.\nSelect an installed Java executable, or install Java and restart HMCL."
        )
    },
    invalid_selected_java: "The selected file is not a compatible Java executable.",
    select_java: "Select Java executable",
    #[cfg(windows)]
    open_java_download_page: "Open Java download page",
};

pub(crate) const ZH_HANS: Messages = Messages {
    invalid_jvm_options: "HMCL_JAVA_OPTS 无效：引号未闭合。",
    self_path_error: "获取程序路径失败。",
    metadata_error: "HMCL 无法启动。\n文件可能不完整或已损坏，请重新下载 HMCL 后再试。",
    invalid_java_home: "HMCL_JAVA_HOME 所指向的 Java 路径无效。\n请更新或删除该变量。",
    java_start_error: "HMCL 无法启动。\n系统无法运行 Java 可执行文件。",
    java_early_exit: |code| format!("HMCL 无法启动。\nJava 在启动 HMCL 时退出，退出码为 {code}。"),
    select_java_prompt: |major| {
        format!(
            "HMCL 需要 Java {major} 或更高版本。\n请选择已安装的 Java 可执行文件，或安装 Java 后重新启动 HMCL。"
        )
    },
    invalid_selected_java: "所选文件不是兼容的 Java 可执行文件。",
    select_java: "选择 Java 可执行文件",
    #[cfg(windows)]
    open_java_download_page: "打开 Java 下载页",
};

pub(crate) const ZH_HANT: Messages = Messages {
    invalid_jvm_options: "HMCL_JAVA_OPTS 無效：引號未閉合。",
    self_path_error: "無法取得啟動器的路徑。",
    metadata_error: "HMCL 無法啟動。\n檔案可能不完整或已損毀，請重新下載 HMCL 後再試。",
    invalid_java_home: "HMCL_JAVA_HOME 指定的 Java 路徑無效。\n請將此環境變數設為有效的 Java 安裝路徑，或移除此變數。",
    java_start_error: "HMCL 無法啟動。\n系統無法執行 Java 執行檔。",
    java_early_exit: |code| format!("HMCL 無法啟動。\nJava 在啟動 HMCL 時結束，結束代碼為 {code}。"),
    select_java_prompt: |major| {
        format!(
            "HMCL 需要 Java {major} 或更新版本。\n請選擇已安裝的 Java 執行檔，或在安裝 Java 後重新啟動 HMCL。"
        )
    },
    invalid_selected_java: "所選檔案不是相容的 Java 執行檔。",
    select_java: "選擇 Java 執行檔",
    #[cfg(windows)]
    open_java_download_page: "開啟 Java 下載頁面",
};

/// Return the translation for the user's preferred UI languages, defaulting to English.
pub(crate) fn current() -> &'static Messages {
    select_messages(&Locale::preferred())
}

/// Use the first supported language. For Chinese, use the region only when the script is absent.
fn select_messages(locales: &[Locale]) -> &'static Messages {
    for locale in locales {
        match locale.language() {
            "en" => return &EN,
            "zh" | "cmn" => {
                if let Some(script) = locale.script() {
                    match script {
                        "Hans" => return &ZH_HANS,
                        "Hant" => return &ZH_HANT,
                        _ => {}
                    }
                }

                if let Some(region) = locale.region() {
                    return match region {
                        "TW" | "HK" | "MO" => &ZH_HANT,
                        _ => &ZH_HANS,
                    }
                }

                return &ZH_HANS;
            }
            _ => continue,
        }
    }
    &EN
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Select a translation for valid test tags in preference order.
    fn messages_for_tags<const N: usize>(tags: [&str; N]) -> &'static Messages {
        select_messages(&tags.map(|tag| Locale::parse(tag).unwrap()))
    }

    /// Unsupported preferences are skipped and an explicit script takes precedence over region.
    #[test]
    fn uses_the_first_supported_language() {
        assert_eq!(
            messages_for_tags(["fr-FR", "zh-CN", "en"]).self_path_error,
            ZH_HANS.self_path_error
        );
        assert_eq!(
            messages_for_tags(["en-GB", "zh-CN"]).self_path_error,
            EN.self_path_error
        );
        assert_eq!(
            messages_for_tags(["ZH-hANS-tw"]).self_path_error,
            ZH_HANS.self_path_error
        );
    }

    /// Bare Chinese and Chinese as used in Singapore both select the Simplified translation.
    #[test]
    fn defaults_chinese_to_simplified_chinese() {
        for tag in ["zh", "zh-SG"] {
            assert_eq!(
                messages_for_tags([tag, "en"]).self_path_error,
                ZH_HANS.self_path_error
            );
        }
    }

    /// Hant selects Traditional Chinese, as do TW, HK and MO when no script is given.
    #[test]
    fn selects_traditional_chinese_by_script_or_region() {
        for tag in ["zh-Hant", "ZH-hAnT-CN", "zh-TW", "zh-HK", "zh-MO", "zH-hK"] {
            assert_eq!(
                messages_for_tags(["fr", tag, "en"]).self_path_error,
                ZH_HANT.self_path_error
            );
        }
    }

    /// English covers both an empty preference list and one containing only unsupported languages.
    #[test]
    fn falls_back_to_english() {
        assert_eq!(select_messages(&[]).self_path_error, EN.self_path_error);
        assert_eq!(
            messages_for_tags(["ja-JP", "fr"]).self_path_error,
            EN.self_path_error
        );
    }
}
