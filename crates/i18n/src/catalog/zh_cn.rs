//! Simplified Chinese, addressing the person as «你», with full-width punctuation.

use crate::Text;

pub fn text(text: Text) -> &'static str {
    match text {
        Text::Minimize => "最小化",
        Text::Maximize => "最大化",
        Text::Restore => "还原",
        Text::Close => "关闭",
        Text::ChooseYourLanguage => "选择语言",
        Text::Continue => "继续",
        Text::SignIn => "登录",
        Text::TryAgain => "重试",
        Text::SessionEnded => "登录已失效，请重新登录以继续。",
        Text::CouldNotStartSignIn => "无法开始登录：{error}",
        Text::WaitingForBrowser => "正在等待浏览器…",
        Text::FinishInBrowser => "请在刚打开的页面中完成登录，然后回到这里。",
        Text::Cancel => "取消",
        Text::CopyLink => "复制链接",
        Text::LinkCopied => "链接已复制。请在你用来登录的浏览器中打开。",
        Text::Welcome => "欢迎，@{username}",
        Text::SessionNotSaved => "钥匙串无法保存此次登录，下次需要重新登录。",
        Text::GetStarted => "开始使用",
        Text::SignInTimedOut => "等待浏览器返回超时。",
        Text::SignInRejected => "登录码已过期或已被使用。",
        Text::WebsiteUnavailable => "网站当前繁忙或暂时无法访问。",
        Text::WebsiteUnreachable => "无法连接到网站，请检查网络连接。",
        Text::WebsiteUnexpected => "网站返回了此版本无法识别的响应。",
        Text::CheckForUpdates => "检查更新",
        Text::SignOut => "退出登录",
        Text::ViewProfile => "查看个人资料",
        Text::Offline => "离线",
        Text::OfflineDetail => "无法连接到网站。你的登录状态会保留，并在后台自动重试。",
        Text::UpdateTitle => "更新 {app}",
        Text::WhatsNew => "更新内容",
        Text::UpdateAndRestart => "更新并重启",
        Text::Later => "稍后",
    }
}
