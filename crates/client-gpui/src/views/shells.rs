//! SSH logins: the card on the connections page (every saved login, open a terminal on one, forget one) and the form
//! that saves one (how it logs in, test, trust the host key, save). The form also shows on a machine's own page when
//! started from there.

use gpui::{Context, Div, FontWeight, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_core::{Resource, ResourceId};
use hestia_proto::{LoginKind, Saved, ShellInfo};

use crate::assets::Icon;
use crate::copy;
use crate::shells::{Form, Method, Stage};
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{
    ICON_SM, button_danger, button_primary, button_primary_busy, button_quiet, card, card_title, empty_state, icon, mono, skeleton_rows, tip, with_icon,
};
use crate::views::saved;
use crate::workspace::Workspace;

/// How the host adapter names a WSL distribution under its Windows machine: `wsl/<name>`.
const WSL_LOCAL: &str = "wsl/";

/// The connections page's SSH logins card: the form while it is open for no machine in particular, else the list.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let shells = &workspace.shells;
    if let Some(form) = shells.form.as_ref().filter(|form| form.resource.is_none()) {
        return form_card(theme, form, cx);
    }
    let mut list = card(theme)
        .child(
            div()
                .flex()
                .items_center()
                .child(div().flex_1().child(card_title(theme, Icon::Terminal, copy::SSH_LOGINS)))
                .child(button_quiet(theme, "ssh-add", copy::ADD_SSH).on_click(cx.listener(|this, _, _, cx| this.open_shell_form(None, cx)))),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::SSH_LEAD))
        .children(shells.error.clone().map(|error| problem(theme, error)));
    if !shells.loaded {
        return list.child(skeleton_rows(theme, "ssh-wait", 2, workspace.chrome.prefs.reduce_motion));
    }
    if shells.list.is_empty() {
        return list.child(empty_state(theme, Icon::Terminal, copy::SSH_EMPTY));
    }
    for shell in &shells.list {
        let (open, forget) = (shell.clone(), shell.id.clone());
        let target = Saved::Shell(shell.id.clone());
        let armed = shells.arming.as_ref() == Some(&shell.id);
        let method = match shell.login {
            LoginKind::Key => copy::LOGIN_KEY,
            LoginKind::Password => copy::LOGIN_PASSWORD,
        };
        let mark = saved::chosen_mark(theme, shell.icon.as_deref(), None, Icon::Terminal, ICON_SM, theme.text_muted);
        // A machine connection's own login: its key, icon and removal are the connection's, so only Open shows.
        let linked = shell.id.starts_with(hestia_proto::LINKED_SHELL);
        list =
            list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(theme.border_faint)
                    .map(|row| if linked { row.child(mark) } else { row.child(saved::mark_button(theme, &target, mark, cx)) })
                    .child(
                        div().flex_1().min_w_0().flex().flex_col().child(div().truncate().text_color(theme.text_primary).child(shell.label.clone())).child(
                            mono(format!("{}:{}  {method}", copy::login_name(&shell.user, &shell.host), shell.port)).text_xs().text_color(theme.text_muted),
                        ),
                    )
                    .when(!linked, |row| {
                        row.child(saved::eye_button(workspace, theme, &target, cx)).child(
                            button_danger(theme, SharedString::from(format!("forget-{}", shell.id)), if armed { copy::FORGET_CONFIRM } else { copy::FORGET })
                                .on_click(cx.listener(move |this, _, _, cx| this.forget_shell(forget.clone(), cx))),
                        )
                    })
                    .child(
                        with_icon(
                            button_primary(theme, SharedString::from(format!("open-{}", shell.id)), copy::OPEN_TERMINAL),
                            Icon::Terminal,
                            theme.action_primary_text,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| this.open_terminal(open.clone(), window, cx))),
                    ),
            );
        list = list.children(saved::under_row(workspace, theme, &target, cx));
    }
    list
}

/// A machine's terminal row on its own page: open the saved login, or set one up. None for a resource with no address
/// and no login, such as a volume.
pub fn for_resource(workspace: &Workspace, theme: &Theme, resource: &Resource, cx: &mut Context<Workspace>) -> Option<Div> {
    if let Some(form) = workspace.shells.form.as_ref().filter(|form| form.resource.as_ref() == Some(&resource.id)) {
        return Some(form_card(theme, form, cx));
    }
    let row = div().flex().flex_wrap().items_center().gap(px(8.0));
    // A WSL distribution has no login of its own: it opens over its Windows machine's.
    if let Some(distro) = wsl_distro(resource)
        && let Some(shell) = resource.parent.as_ref().and_then(|parent| workspace.shell_for(parent))
    {
        return Some(row.child(wsl_button(theme, shell, distro, true, cx)));
    }
    if let Some(shell) = workspace.shell_for(&resource.id) {
        let open = shell.clone();
        let distros: Vec<_> = workspace
            .find(&resource.id)
            .map(|(provider, _)| provider.resources.iter().filter(|child| child.parent.as_ref() == Some(&resource.id)).filter_map(wsl_distro).collect())
            .unwrap_or_default();
        return Some(
            row.child(
                with_icon(button_primary(theme, "detail-terminal", copy::OPEN_TERMINAL), Icon::Terminal, theme.action_primary_text)
                    .on_click(cx.listener(move |this, _, window, cx| this.open_terminal(open.clone(), window, cx))),
            )
            .children(distros.into_iter().map(|distro| wsl_button(theme, shell, distro, false, cx))),
        );
    }
    crate::shells::address(resource)?;
    let target = resource.clone();
    Some(row.child(button_quiet(theme, "detail-ssh", copy::SET_UP_SSH).on_click(cx.listener(move |this, _, _, cx| this.open_shell_form(Some(&target), cx)))))
}

/// The distribution `resource` stands for when it is one of a Windows machine's WSL distributions, by a name
/// `wsl.exe` takes.
fn wsl_distro(resource: &Resource) -> Option<&str> {
    let local = resource.id.as_str().split_once(ResourceId::SEPARATOR)?.1;
    local.strip_prefix(WSL_LOCAL).filter(|distro| hestia_proto::valid_distro(distro))
}

/// A button that opens `shell`'s machine straight into WSL distribution `distro`; the dark plate when `primary`.
fn wsl_button(theme: &Theme, shell: &ShellInfo, distro: &str, primary: bool, cx: &mut Context<Workspace>) -> gpui::Stateful<Div> {
    let (open, name) = (shell.clone(), distro.to_owned());
    let words = copy::open_in_wsl(distro);
    let key = SharedString::from(format!("detail-wsl-{distro}"));
    let button = if primary {
        with_icon(button_primary(theme, key, words), Icon::Terminal, theme.action_primary_text)
    } else {
        with_icon(button_quiet(theme, key, words), Icon::Terminal, theme.text_secondary)
    };
    button.tooltip(tip(copy::OPEN_IN_WSL_HINT)).on_click(cx.listener(move |this, _, window, cx| this.open_wsl_terminal(open.clone(), name.clone(), window, cx)))
}

/// The form that saves a login.
pub fn form_card(theme: &Theme, form: &Form, cx: &mut Context<Workspace>) -> Div {
    let busy = matches!(form.stage, Stage::Testing | Stage::Saving);
    let choices = methods(theme, form, cx);
    form_body(theme, form, choices, busy, cx)
}

/// How the login proves who it is, as a segmented choice.
fn methods(theme: &Theme, form: &Form, cx: &mut Context<Workspace>) -> Div {
    let mut choices = div().flex().gap(px(4.0)).p(px(3.0)).rounded(px(9.0)).bg(theme.alpha_4);
    for method in Method::ALL {
        let chosen = form.method == method;
        let words = match method {
            Method::Made => copy::LOGIN_MADE,
            Method::File => copy::LOGIN_FILE,
            Method::Password => copy::LOGIN_PASSWORD,
        };
        let hover = theme.alpha_6;
        choices = choices.child(
            div()
                .id(SharedString::from(format!("method-{words}")))
                .flex_1()
                .flex()
                .justify_center()
                .py(px(5.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .when(chosen, |tab| tab.bg(theme.surface_card).shadow(theme.shadow_card()).text_color(theme.text_primary))
                .when(!chosen, |tab| tab.text_color(theme.text_secondary).hover(move |style| style.bg(hover)))
                .child(words)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_method(method, cx))),
        );
    }
    choices
}

/// The form's fields, what the test found, and its buttons.
fn form_body(theme: &Theme, form: &Form, choices: Div, busy: bool, cx: &mut Context<Workspace>) -> Div {
    let login = match form.method {
        Method::Made => match &form.made {
            None => div().flex().child(button_quiet(theme, "make-key", copy::MAKE_KEY).on_click(cx.listener(|this, _, _, cx| this.make_key(cx)))),
            Some(made) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.alpha_4)
                .child(div().text_xs().text_color(theme.text_secondary).child(copy::MADE_KEY_HINT))
                .child(mono(made.public.clone()).text_xs().text_color(theme.text_primary))
                .child(
                    div().flex().child(
                        button_quiet(theme, "copy-public", if form.copied { copy::COPIED } else { copy::COPY_PUBLIC_KEY })
                            .on_click(cx.listener(|this, _, _, cx| this.copy_public_key(cx))),
                    ),
                ),
        },
        Method::File => {
            field(theme, copy::FIELD_KEY_FILE, form.key_file.clone()).child(div().text_xs().text_color(theme.text_muted).child(copy::KEY_FILE_HINT))
        }
        Method::Password => field(theme, copy::FIELD_PASSWORD, form.password.clone()),
    };

    let address = if form.through.is_some() {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_sm()
            .text_color(theme.text_secondary)
            .child(icon(Icon::Gateway, ICON_SM, theme.text_secondary))
            .child(copy::THROUGH_LINK)
    } else {
        div().flex().gap(px(12.0)).child(field(theme, copy::FIELD_HOST, form.host.clone()).flex_1()).child(field(
            theme,
            copy::FIELD_PORT,
            super::ports::field(theme, form.port.clone(), form.port_open, cx),
        ))
    };
    let mut body = card(theme)
        .child(card_title(theme, Icon::Key, copy::SSH_FORM_TITLE))
        .child(field(theme, copy::FIELD_NAME, form.label.clone()))
        .child(address)
        .children(super::ports::preset(form.port.read(cx).text()).filter(|preset| !preset.ssh && form.through.is_none()).map(|preset| {
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .text_xs()
                .text_color(theme.warning)
                .child(div().flex_none().child(icon(Icon::Warning, ICON_SM, theme.warning)))
                .child(div().flex_1().min_w_0().child(copy::port_not_ssh(preset.name, preset.port)))
        }))
        .child(field(theme, copy::FIELD_USER, form.user.clone()))
        .child(field(theme, copy::FIELD_LOGIN, choices))
        .child(login)
        .children(form.error.clone().map(|error| problem(theme, error)));

    if let Stage::Tested(fingerprint) = &form.stage {
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.alpha_4)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_color(theme.success)
                        .child(icon(Icon::Check, ICON_SM, theme.success))
                        .child(copy::LOGIN_WORKED),
                )
                .child(mono(fingerprint.clone()).text_xs().text_color(theme.text_primary)),
        );
    }

    let primary = match &form.stage {
        Stage::Editing => button_primary(theme, "ssh-test", copy::TEST_LOGIN).on_click(cx.listener(|this, _, _, cx| this.test_shell_form(cx))),
        Stage::Testing => button_primary_busy(theme, "ssh-test", copy::TESTING),
        Stage::Tested(_) => button_primary(theme, "ssh-save", copy::TRUST_SAVE).on_click(cx.listener(|this, _, window, cx| this.save_shell_form(window, cx))),
        Stage::Saving => button_primary_busy(theme, "ssh-save", copy::SAVING),
    };
    body.child(
        div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .when(matches!(form.stage, Stage::Tested(_)), |row| {
                row.child(button_quiet(theme, "ssh-retest", copy::TEST_LOGIN).on_click(cx.listener(|this, _, _, cx| this.test_shell_form(cx))))
            })
            .when(!busy, |row| row.child(button_quiet(theme, "ssh-cancel", copy::CANCEL).on_click(cx.listener(|this, _, _, cx| this.close_shell_form(cx)))))
            .child(primary),
    )
}
