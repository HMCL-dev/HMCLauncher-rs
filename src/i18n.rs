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

pub(crate) const ZH_CN: Messages = Messages {
    self_path_error: "获取程序路径失败。",
    invalid_java_home: "HMCL_JAVA_HOME 所指向的 Java 路径无效，请更新或删除该变量。\n",
    java_required: "HMCL 需要 Java 17 或更高版本才能运行。",
    download_java_prompt: "点击“确定”开始下载 Java。\n请在安装 Java 完成后重新启动 HMCL。",
};
