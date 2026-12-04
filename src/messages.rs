use crate::java::JavaSelectionError::{self, *};
use crate::locale::Locale;
use crate::platform::{Arch, JAVA_EXECUTABLE_NAME};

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
    pub(crate) java_early_exit: fn(&str) -> String,
    /// Shown when the JVM options cannot be split into arguments.
    pub(crate) invalid_jvm_options: &'static str,
    /// Shown when no compatible Java was found.
    pub(crate) select_java_prompt: fn(u16) -> String,
    /// Installation guidance for the Unix prompt.
    #[cfg(unix)]
    pub(crate) java_install_hint: &'static str,
    /// Shown when the selected executable fails validation.
    pub(crate) invalid_selected_java: fn(JavaSelectionError, u16) -> String,
    /// Action for choosing an installed Java runtime.
    #[cfg(windows)]
    pub(crate) select_java: &'static str,
    /// File picker title for selecting the executable.
    pub(crate) select_java_executable: &'static str,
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
    select_java_prompt: |major| format!("HMCL requires Java {major} or later."),
    #[cfg(unix)]
    java_install_hint: "Select an installed Java executable, or install Java and restart HMCL.",
    invalid_selected_java: |error, minimum| {
        match error {
        InvalidExecutable => format!("Select {JAVA_EXECUTABLE_NAME} from the bin folder of your Java installation."),
        UnknownVersion => "HMCL could not read the Java version from this installation.\nSelect another Java installation.".into(),
        TooOld(major) => format!("Java {major} is too old for HMCL. Please select Java {minimum} or later."),
        UnknownArch => format!("HMCL could not identify the processor architecture of this Java installation.\nSelect Java for {}.", Arch::current().display_name()),
        UnsupportedArch(arch) => format!("This computer cannot run Java for {}.\nSelect Java for {}.", arch.display_name(), Arch::current().display_name()),
    }
    },
    #[cfg(windows)]
    select_java: "Select an installed Java runtime",
    select_java_executable: "Select Java",
    #[cfg(windows)]
    open_java_download_page: "Download Java\nOpen the download page in your browser",
};

pub(crate) const ZH_HANS: Messages = Messages {
    invalid_jvm_options: "HMCL_JAVA_OPTS 无效：引号未闭合。",
    self_path_error: "获取程序路径失败。",
    metadata_error: "HMCL 无法启动。\n文件可能不完整或已损坏，请重新下载 HMCL 后再试。",
    invalid_java_home: "HMCL_JAVA_HOME 所指向的 Java 路径无效。\n请更新或删除该变量。",
    java_start_error: "HMCL 无法启动。\n系统无法运行 Java 可执行文件。",
    java_early_exit: |code| format!("HMCL 无法启动。\nJava 在启动 HMCL 时退出，退出码为 {code}。"),
    select_java_prompt: |major| format!("HMCL 需要 Java {major} 或更高版本。"),
    #[cfg(unix)]
    java_install_hint: "请选择已安装的 Java 可执行文件，或安装 Java 后重新启动 HMCL。",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => {
            format!("请选择 Java 安装目录下 bin 文件夹中的 {JAVA_EXECUTABLE_NAME}。")
        }
        UnknownVersion => "无法读取这份 Java 的版本号。\n请选择另一份已安装的 Java。".into(),
        TooOld(major) => {
            format!("所选 Java 版本过低（Java {major}），请选择 Java {minimum} 或更高版本。")
        }
        UnknownArch => format!(
            "无法识别这份 Java 适用的处理器架构。\n请选择适用于 {} 的 Java。",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "这台电脑无法运行 {} 版 Java。\n请选择适用于 {} 的 Java。",
            arch.display_name(),
            Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "选择已安装的 Java",
    select_java_executable: "选择 Java",
    #[cfg(windows)]
    open_java_download_page: "下载 Java\n在浏览器中打开下载页",
};

pub(crate) const ZH_HANT: Messages = Messages {
    invalid_jvm_options: "HMCL_JAVA_OPTS 無效：引號未閉合。",
    self_path_error: "無法取得啟動器的路徑。",
    metadata_error: "HMCL 無法啟動。\n檔案可能不完整或已損毀，請重新下載 HMCL 後再試。",
    invalid_java_home: "HMCL_JAVA_HOME 指定的 Java 路徑無效。\n請將此環境變數設為有效的 Java 安裝路徑，或移除此變數。",
    java_start_error: "HMCL 無法啟動。\n系統無法執行 Java 執行檔。",
    java_early_exit: |code| {
        format!("HMCL 無法啟動。\nJava 在啟動 HMCL 時結束，結束代碼為 {code}。")
    },
    select_java_prompt: |major| format!("HMCL 需要 Java {major} 或更新版本。"),
    #[cfg(unix)]
    java_install_hint: "請選擇已安裝的 Java 執行檔，或在安裝 Java 後重新啟動 HMCL。",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => {
            format!("請選擇 Java 安裝目錄下 bin 資料夾中的 {JAVA_EXECUTABLE_NAME}。")
        }
        UnknownVersion => "無法讀取這份 Java 的版本號碼。\n請選擇另一份已安裝的 Java。".into(),
        TooOld(major) => {
            format!("所選 Java 版本過低（Java {major}），請選擇 Java {minimum} 或更新版本。")
        }
        UnknownArch => format!(
            "無法辨識這份 Java 適用的處理器架構。\n請選擇適用於 {} 的 Java。",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "這台電腦無法執行 {} 版 Java。\n請選擇適用於 {} 的 Java。",
            arch.display_name(),
            Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "選擇已安裝的 Java",
    select_java_executable: "選擇 Java",
    #[cfg(windows)]
    open_java_download_page: "下載 Java\n在瀏覽器中開啟下載頁面",
};

pub(crate) const LZH: Messages = Messages {
    invalid_jvm_options: "HMCL_JAVA_OPTS 有誤，引號未合。",
    self_path_error: "啟者所在之徑不可得。",
    metadata_error: "HMCL 未能啟。\n此案或有殘缺，宜更引 HMCL 而試之。",
    invalid_java_home: "循 HMCL_JAVA_HOME 所指之徑，未得爪哇。\n宜正其值，或除此變數。",
    java_start_error: "HMCL 未能啟。\n此機不能行所擇之爪哇。",
    java_early_exit: |code| format!("HMCL 未能啟。\n爪哇方啟 HMCL 而退，其退出碼為 {code}。"),
    select_java_prompt: |major| format!("啟 HMCL 須爪哇 {major} 或其後之版。"),
    #[cfg(unix)]
    java_install_hint: "宜擇已裝之爪哇，或先裝爪哇，再啟 HMCL。",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => format!("宜於爪哇所裝之處，擇 bin 夾中之 {JAVA_EXECUTABLE_NAME}。"),
        UnknownVersion => "此爪哇之版號不可得。\n宜另擇已裝之爪哇。".into(),
        TooOld(major) => format!("所擇爪哇 {major} 已舊，宜擇爪哇 {minimum} 或其後之版。"),
        UnknownArch => format!(
            "未能辨此爪哇所適之機。\n宜擇適於 {} 之爪哇。",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "此機不能行 {} 版爪哇。\n宜擇適於 {} 之爪哇。",
            arch.display_name(),
            Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "擇已裝之爪哇",
    select_java_executable: "擇爪哇",
    #[cfg(windows)]
    open_java_download_page: "引爪哇\n以瀏覽器啟其網頁",
};

pub(crate) const JA: Messages = Messages {
    invalid_jvm_options: "HMCL_JAVA_OPTS の引用符が閉じていません。",
    self_path_error: "ランチャーの実行ファイルのパスを取得できませんでした。",
    metadata_error: "HMCL を起動できませんでした。\nファイルが不完全か、破損している可能性があります。HMCL を再度ダウンロードしてください。",
    invalid_java_home: "HMCL_JAVA_HOME が指す場所に Java が見つかりません。\nJava のインストール先を指定するか、この環境変数を削除してください。",
    java_start_error: "HMCL を起動できませんでした。\nシステムが Java の実行ファイルを起動できませんでした。",
    java_early_exit: |code| format!("HMCL を起動できませんでした。\n起動中に Java が終了コード {code} で終了しました。"),
    select_java_prompt: |major| format!("HMCL には Java {major} 以降が必要です。"),
    #[cfg(unix)]
    java_install_hint: "インストール済みの Java の実行ファイルを選択するか、Java をインストールして HMCL を再起動してください。",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => format!("Java のインストール先にある bin フォルダーから {JAVA_EXECUTABLE_NAME} を選択してください。"),
        UnknownVersion => "選択した Java のバージョンを読み取れませんでした。\n別の Java を選択してください。".into(),
        TooOld(major) => format!("選択した Java {major} は古すぎます。Java {minimum} 以降を選択してください。"),
        UnknownArch => format!(
            "選択した Java の対象アーキテクチャを特定できませんでした。\n{} 用の Java を選択してください。",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "このコンピューターでは {} 用の Java を実行できません。\n{} 用の Java を選択してください。",
            arch.display_name(), Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "インストール済みの Java を選択",
    select_java_executable: "Java を選択",
    #[cfg(windows)]
    open_java_download_page: "Java をダウンロード\nブラウザーでダウンロードページを開く",
};

pub(crate) const ES: Messages = Messages {
    invalid_jvm_options: "Falta cerrar una comilla en HMCL_JAVA_OPTS.",
    self_path_error: "No se pudo obtener la ruta del ejecutable del lanzador.",
    metadata_error: "No se pudo iniciar HMCL.\nEs posible que el archivo esté incompleto o dañado. Vuelve a descargar HMCL.",
    invalid_java_home: "No se encontró Java en la ruta indicada por HMCL_JAVA_HOME.\nIndica la ruta de instalación de Java o elimina esta variable de entorno.",
    java_start_error: "No se pudo iniciar HMCL.\nEl sistema no pudo ejecutar Java.",
    java_early_exit: |code| format!("No se pudo iniciar HMCL.\nJava se cerró durante el inicio con el código de salida {code}."),
    select_java_prompt: |major| format!("HMCL requiere Java {major} o una versión posterior."),
    #[cfg(unix)]
    java_install_hint: "Selecciona el ejecutable de una instalación de Java o instala Java y reinicia HMCL.",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => format!("Selecciona {JAVA_EXECUTABLE_NAME} en la carpeta bin de tu instalación de Java."),
        UnknownVersion => "No se pudo determinar la versión de Java.\nSelecciona otra instalación de Java.".into(),
        TooOld(major) => format!("Java {major} es demasiado antiguo. Selecciona Java {minimum} o una versión posterior."),
        UnknownArch => format!(
            "No se pudo determinar la arquitectura de esta instalación de Java.\nSelecciona Java para {}.",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "Este equipo no puede ejecutar Java para {}.\nSelecciona Java para {}.",
            arch.display_name(), Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "Seleccionar una instalación de Java",
    select_java_executable: "Seleccionar Java",
    #[cfg(windows)]
    open_java_download_page: "Descargar Java\nAbrir la página de descarga en el navegador",
};

pub(crate) const RU: Messages = Messages {
    invalid_jvm_options: "В HMCL_JAVA_OPTS не закрыта кавычка.",
    self_path_error: "Не удалось определить путь к исполняемому файлу лаунчера.",
    metadata_error: "Не удалось запустить HMCL.\nВозможно, файл повреждён или загружен не полностью. Скачайте HMCL ещё раз.",
    invalid_java_home: "Java не найдена по пути, указанному в HMCL_JAVA_HOME.\nУкажите путь к установленной Java или удалите эту переменную среды.",
    java_start_error: "Не удалось запустить HMCL.\nСистеме не удалось запустить исполняемый файл Java.",
    java_early_exit: |code| format!("Не удалось запустить HMCL.\nПри запуске Java завершила работу с кодом {code}."),
    select_java_prompt: |major| format!("Для HMCL требуется Java {major} или новее."),
    #[cfg(unix)]
    java_install_hint: "Выберите исполняемый файл установленной Java или установите Java и перезапустите HMCL.",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => format!("Выберите файл {JAVA_EXECUTABLE_NAME} в папке bin установленной Java."),
        UnknownVersion => "Не удалось определить версию Java.\nВыберите другую установленную Java.".into(),
        TooOld(major) => format!("Выбранная версия Java ({major}) устарела. Выберите Java {minimum} или новее."),
        UnknownArch => format!(
            "Не удалось определить архитектуру выбранной Java.\nВыберите Java для {}.",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "На этом компьютере нельзя запустить Java для {}.\nВыберите Java для {}.",
            arch.display_name(), Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "Выбрать установленную Java",
    select_java_executable: "Выбрать Java",
    #[cfg(windows)]
    open_java_download_page: "Скачать Java\nОткрыть страницу загрузки в браузере",
};

pub(crate) const UK: Messages = Messages {
    invalid_jvm_options: "У HMCL_JAVA_OPTS пропущено закривальні лапки.",
    self_path_error: "Не вдалося визначити шлях до виконуваного файлу запуску HMCL.",
    metadata_error: "Не вдалося запустити HMCL.\nМожливо, файл пошкоджено або завантажено не повністю. Завантажте HMCL ще раз.",
    invalid_java_home: "За шляхом, указаним у HMCL_JAVA_HOME, не знайдено Java.\nУкажіть шлях до встановленої Java або видаліть цю змінну середовища.",
    java_start_error: "Не вдалося запустити HMCL.\nСистемі не вдалося запустити виконуваний файл Java.",
    java_early_exit: |code| format!("Не вдалося запустити HMCL.\nПід час запуску Java завершила роботу з кодом {code}."),
    select_java_prompt: |major| format!("Для HMCL потрібна Java {major} або новіша версія."),
    #[cfg(unix)]
    java_install_hint: "Виберіть виконуваний файл установленої Java або встановіть Java й перезапустіть HMCL.",
    invalid_selected_java: |error, minimum| match error {
        InvalidExecutable => format!("Виберіть файл {JAVA_EXECUTABLE_NAME} у теці bin установленої Java."),
        UnknownVersion => "Не вдалося визначити версію Java.\nВиберіть іншу встановлену Java.".into(),
        TooOld(major) => format!("Вибрана версія Java ({major}) застаріла. Виберіть Java {minimum} або новішу версію."),
        UnknownArch => format!(
            "Не вдалося визначити архітектуру вибраної Java.\nВиберіть Java для {}.",
            Arch::current().display_name()
        ),
        UnsupportedArch(arch) => format!(
            "Цей комп’ютер не може запустити Java для {}.\nВиберіть Java для {}.",
            arch.display_name(), Arch::current().display_name()
        ),
    },
    #[cfg(windows)]
    select_java: "Вибрати встановлену Java",
    select_java_executable: "Вибрати Java",
    #[cfg(windows)]
    open_java_download_page: "Завантажити Java\nВідкрити сторінку завантаження в браузері",
};

/// Select the translation for the preferred UI locales.
pub(crate) fn current() -> &'static Messages {
    select_messages(&Locale::preferred())
}

/// Use the first supported language. For Chinese, use the region only when the script is absent.
fn select_messages(locales: &[Locale]) -> &'static Messages {
    for locale in locales {
        match locale.language() {
            "en" => return &EN,
            "es" => return &ES,
            "ja" => return &JA,
            "lzh" => return &LZH,
            "ru" => return &RU,
            "uk" => return &UK,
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

    #[test]
    fn selects_translations_by_primary_language() {
        for (tag, regional_tag, expected) in [
            ("ja", "ja-JP", &JA),
            ("es", "es-MX", &ES),
            ("ru", "ru-RU", &RU),
            ("uk", "uk-UA", &UK),
        ] {
            for preference in [tag, regional_tag] {
                assert_eq!(
                    messages_for_tags(["fr", preference, "en"]).select_java_executable,
                    expected.select_java_executable
                );
            }
        }
    }

    #[test]
    fn selects_literary_chinese_in_preference_order() {
        for tag in ["lzh", "LZH-Hant-TW"] {
            assert_eq!(
                messages_for_tags(["fr", tag, "zh-Hant"]).select_java_executable,
                LZH.select_java_executable
            );
        }
        assert_eq!(
            messages_for_tags(["zh-Hant", "lzh"]).select_java_executable,
            ZH_HANT.select_java_executable
        );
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
            messages_for_tags(["de-DE", "fr"]).self_path_error,
            EN.self_path_error
        );
    }
}
