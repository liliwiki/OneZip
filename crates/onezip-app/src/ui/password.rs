//! 需要密码时弹出的密码框（保存的密码都试过、都不对之后）。勾选"记住这个密码"的，
//! 解压成功后保存到设置的"密码"页。

use std::rc::Rc;

use slint::ComponentHandle;

use super::{App, show_dialog};
use crate::PasswordDialog;
use crate::tasks::Status;

pub(super) fn ask_password(app: &Rc<App>, id: u64) {
    let Some(task) = app.tasks.get(id) else { return };
    let Ok(d) = PasswordDialog::new() else { return };
    d.set_archive(task.archive_name().into());
    d.set_retry(matches!(task.status, Status::NeedsPassword { retry: true }));
    let cancel = {
        let app = Rc::downgrade(app);
        move || {
            if let Some(app) = app.upgrade()
                && let Some(d) = app.password.borrow_mut().take()
            {
                let _ = d.hide();
            }
        }
    };
    d.on_reject(cancel.clone());
    // 标题栏的叉等于取消：不清掉的话，之后别的压缩包要密码时不会再自动弹。
    d.window().on_close_requested(move || {
        cancel();
        slint::CloseRequestResponse::HideWindow
    });
    d.on_accept({
        let app = Rc::downgrade(app);
        move || {
            let Some(app) = app.upgrade() else { return };
            let Some(d) = app.password.borrow_mut().take() else {
                return;
            };
            let pw = d.get_password().to_string();
            let remember = d.get_remember();
            let _ = d.hide();
            if !pw.is_empty() {
                app.tasks.set_password(id, pw, remember);
                // 密码不对时，小压缩包可能在两次刷新之间就又回到"需要密码"，
                // 刷新时看不出状态变过：这里就移出，保证还会再弹一次。
                app.prompted.borrow_mut().remove(&id);
            }
        }
    });
    if let Some(old) = app.password.borrow_mut().take() {
        let _ = old.hide();
    }
    show_dialog(app, &d);
    *app.password.borrow_mut() = Some(d);
}
