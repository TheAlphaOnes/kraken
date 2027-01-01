mod agents;
mod devices;
mod downloads;
mod dropped_files;
mod file_limit;
mod hello;
mod key_repeat;
mod leaving;
mod notify;
mod performance;
mod project;
mod reports;
mod saving;
mod sealed_page;
mod servers;
mod skills;
mod terminal;
mod themes;
mod updates;
mod voice;
mod web;
mod web_pages;
mod window_controls;

use tauri::{Manager, RunEvent, WebviewWindowBuilder, webview::PageLoadEvent};

pub use agents::ran_as_bridge;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    performance::begin();
    key_repeat::enable();
    file_limit::raise();
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(leaving::menu).on_menu_event(leaving::on_menu_event);
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(project::Projects::default())
        .manage(project::clone::Clones::default())
        .manage(project::Searches::default())
        .manage(themes::ThemeWatcher::default())
        .manage(terminal::Terminals::default())
        .manage(agents::Agents::default())
        .manage(servers::Servers::default())
        .manage(dropped_files::DroppedFiles::default())
        .manage(leaving::Leaving::default())
        .manage(performance::Performance::default())
        .manage(hello::SignIns::default())
        .on_window_event(leaving::on_window_event)
        .on_window_event(dropped_files::remember)
        .on_page_load(|webview, page| {
            if page.event() == PageLoadEvent::Started {
                webview.state::<agents::Agents>().close_all();
                devices::close_all();
            }
        })
        .register_uri_scheme_protocol(sealed_page::SCHEME, |_, _| sealed_page::respond())
        .register_asynchronous_uri_scheme_protocol(project::media::SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || responder.respond(project::media::respond(&app, &request)));
        })
        .invoke_handler(tauri::generate_handler![
            leaving::restart_app,
            leaving::leave_now,
            leaving::leave_later,
            updates::update_find,
            hello::hello_read,
            hello::hello_sign_in,
            hello::hello_cancel,
            hello::hello_sign_out,
            reports::reports_set,
            reports::reports_read,
            reports::reports_event,
            reports::reports_crash,
            performance::performance_now,
            performance::performance_history,
            performance::performance_freeze,
            performance::performance_forget,
            notify::notify,
            notify::notify_count,
            notify::notify_settings,
            window_controls::set_window_controls_visible,
            window_controls::show_window,
            project::project_list,
            project::project_choose,
            project::begin::project_places,
            project::begin::project_choose_place,
            project::begin::project_begin,
            project::clone::project_clone_start,
            project::clone::project_clone_cancel,
            project::clone::project_clone_retry,
            project::clone::project_clone_list,
            project::clone::project_clone_discard,
            project::project_open,
            project::project_remove,
            project::project_entries,
            project::project_files,
            project::project_read,
            project::project_picture,
            project::media::project_media,
            project::project_search,
            project::project_write,
            project::project_create,
            project::project_rename,
            project::project_duplicate,
            project::project_trash,
            project::project_enter,
            project::trust::project_doubts,
            project::trust::project_trust,
            project::git_head,
            project::git_branches,
            project::git_switch,
            project::worktrees::git_add_worktree,
            project::worktrees::git_restore_worktree,
            project::worktrees::git_gone_worktree,
            project::worktrees::git_remove_worktree,
            project::worktrees::git_worktrees,
            project::worktrees::git_delete_branch,
            project::worktrees::git_rename_branch,
            project::worktrees::git_worktree_setup,
            project::worktrees::git_change_worktree_setup,
            project::git_changes,
            project::git_commits,
            project::git_patch,
            project::git_snapshot,
            project::git_touched,
            project::git_put_back,
            project::publish::git_init,
            project::publish::git_commit,
            project::publish::git_undo_commit,
            project::publish::git_discard,
            project::unfinished::git_finish,
            project::unfinished::git_cancel,
            project::join::git_rebase_problem,
            project::join::git_join,
            project::parts::git_discard_part,
            project::remote::git_sync,
            project::remote::git_unpushed,
            project::remote::git_fetch,
            project::remote::git_push,
            project::publish::git_stop,
            project::remote::git_pull,
            project::github::github_repositories,
            project::github::github_names,
            project::github::github_look,
            project::github::github_draft,
            project::github::github_create,
            project::github::github_methods,
            project::github::github_merge,
            project::github::github_change,
            project::github::github_failures,
            project::github::github_comments,
            project::github::github_pull_requests,
            project::github::github_issues,
            project::github::github_items,
            project::github::github_read,
            project::github::github_runs,
            project::github::github_run,
            project::github::github_job_log,
            project::github::github_change_run,
            project::github::github_run_failures,
            project::github::github_comment,
            project::github::github_check_out,
            project::github::github_publish,
            project::kraken_list,
            project::kraken_search,
            project::kraken_read,
            project::kraken_write,
            project::kraken_append,
            project::kraken_file_write,
            project::kraken_file_read,
            project::kraken_files_copy,
            project::kraken_space,
            project::kraken_waits,
            project::kraken_tidy,
            project::kraken_rename,
            project::kraken_trash,
            project::kraken_skills,
            skills::skills_popular,
            skills::skills_search,
            skills::skills_audits,
            skills::skills_in_project,
            skills::skills_with_update,
            skills::skill_look,
            skills::skill_open,
            skills::skill_add,
            skills::skill_remove,
            skills::skill_make,
            themes::themes_read,
            themes::themes_write,
            themes::themes_load,
            terminal::terminal_set_theme,
            terminal::terminal_open,
            terminal::terminal_follow,
            terminal::terminal_list,
            terminal::terminal_close,
            terminal::terminal_attach,
            terminal::terminal_detach,
            terminal::terminal_input,
            terminal::terminal_drawn,
            terminal::terminal_paste,
            terminal::terminal_copy,
            terminal::terminal_find,
            terminal::terminal_link_at,
            terminal::terminal_text,
            terminal::terminal_is_busy,
            dropped_files::dropped_file_read,
            dropped_files::dropped_folders,
            dropped_files::folder_choose,
            agents::added::agent_added,
            agents::added::agent_add,
            agents::added::agent_remove,
            agents::registry::agent_registry,
            agents::registry::agent_registry_icons,
            agents::registry::agent_registry_kept_icons,
            agents::registry::agent_add_listed,
            agents::agent_listing,
            agents::agent_sign_in,
            agents::agent_offer,
            agents::agent_limits,
            agents::agent_history,
            agents::accounts::agent_accounts,
            agents::accounts::agent_add_account,
            agents::accounts::agent_remove_account,
            agents::agent_past_sessions,
            agents::agent_recall,
            agents::writer::agent_write_commit,
            agents::writer::agent_write_pull_request,
            agents::writer::agent_write_title,
            agents::agent_open,
            agents::agent_prompt,
            agents::agent_answer,
            agents::agent_app_answer,
            agents::agent_stop,
            agents::agent_steer,
            agents::agent_take_back,
            agents::agent_assign,
            agents::agent_stop_subagent,
            agents::agent_write_to_subagent,
            agents::agent_stop_task,
            agents::agent_task_output,
            agents::agent_close,
            voice::voice_set_key,
            voice::voice_hear,
            voice::live::voice_open,
            voice::live::voice_say,
            voice::live::voice_close,
            servers::browser_settings,
            servers::browser_change,
            servers::browser_step,
            servers::browser_close,
            servers::server_list,
            servers::server_save,
            servers::server_switch,
            servers::server_remove,
            servers::server_check,
            servers::server_clashes,
            servers::server_reachable,
            servers::server_found,
            servers::server_import,
            servers::server_sign_in,
            servers::server_cancel_sign_in,
            servers::server_sign_out,
            devices::device_look,
            devices::device_start,
            devices::device_stop,
            devices::device_launch,
            devices::device_open,
            devices::device_say,
            devices::device_drawn,
            devices::device_close,
            web_pages::web_open,
            web_pages::web_show,
            web_pages::web_focus,
            web_pages::web_go,
            web_pages::web_step,
            web_pages::web_look,
            web_pages::web_close,
            web_pages::web_probe,
            web_pages::web_clear,
            web_pages::web_remove_profile
        ])
        .setup(|app| {
            if let Err(error) = app.state::<project::Projects>().restore(app.handle()) {
                eprintln!("could not open the projects from last time: {error}");
            }
            // The window is built here, not from the config alone, because a
            // download handler can only be attached to a builder.
            let config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("tauri.conf.json has no window")?;
            let window = WebviewWindowBuilder::from_config(app, &config)?.on_download(downloads::handler()).build()?;
            window_controls::show_at_last(window);
            performance::watch(app.handle());
            reports::install(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                app.state::<agents::Agents>().quit();
                app.state::<servers::Servers>().quit();
                app.state::<project::clone::Clones>().quit();
                web_pages::quit();
                devices::quit();
            }
        });
}
