use tauri::{
    AppHandle, Emitter, Manager, Wry,
    menu::{Menu, MenuItem, PredefinedMenuItem as Std, Submenu},
};

pub fn set(app: &AppHandle) -> tauri::Result<()> {
    let own = |id: &str, text: &str, key: &str| MenuItem::with_id(app, id, text, true, Some(key));
    let line = || Std::separator(app);
    let menu: Menu<Wry> = Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "Seren",
                true,
                &[
                    &Std::about(app, Some("關於 Seren"), None)?,
                    &line()?,
                    &own("settings", "設定…", "Cmd+,")?,
                    &line()?,
                    &Std::hide(app, Some("隱藏 Seren"))?,
                    &Std::hide_others(app, Some("隱藏其他"))?,
                    &Std::show_all(app, Some("全部顯示"))?,
                    &line()?,
                    &Std::quit(app, Some("結束 Seren"))?,
                ],
            )?,
            &Submenu::with_items(app, "檔案", true, &[&own("new", "新合輯", "Cmd+N")?, &own("add", "加入資料夾…", "Cmd+O")?, &line()?, &Std::close_window(app, Some("關閉視窗"))?])?,
            &Submenu::with_items(
                app,
                "編輯",
                true,
                &[
                    &own("undo", "復原", "Cmd+Z")?,
                    &line()?,
                    &Std::cut(app, Some("剪下"))?,
                    &Std::copy(app, Some("拷貝"))?,
                    &Std::paste(app, Some("貼上"))?,
                    &own("all", "全選", "Cmd+A")?,
                    &line()?,
                    &own("find", "找圖", "Cmd+F")?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "顯示方式",
                true,
                &[&own("library", "圖庫", "Cmd+1")?, &own("albums", "合輯", "Cmd+2")?, &own("desk", "桌面", "Cmd+3")?, &own("tidy", "整理", "Cmd+4")?, &line()?, &own("bigger", "縮圖放大", "Cmd+=")?, &own("smaller", "縮圖縮小", "Cmd+-")?, &line()?, &Std::fullscreen(app, Some("進入全螢幕"))?],
            )?,
            &Submenu::with_items(
                app,
                "圖片",
                true,
                &[
                    // Space, ↩, ⌘C and ⌘⌫ can't be shortcuts here, they would steal typing, so the interface listens for them itself
                    &MenuItem::with_id(app, "big", "看大圖", true, None::<&str>)?,
                    &own("try", "在真的桌面上試看", "Cmd+T")?,
                    &MenuItem::with_id(app, "hang", "掛到選定的螢幕", true, None::<&str>)?,
                    &MenuItem::with_id(app, "each", "掛到每一個螢幕", true, None::<&str>)?,
                    &line()?,
                    &own("into", "加入合輯…", "Cmd+L")?,
                    &own("reveal", "在 Finder 中顯示", "Cmd+R")?,
                    &MenuItem::with_id(app, "copy", "拷貝圖片", true, None::<&str>)?,
                    &line()?,
                    &MenuItem::with_id(app, "trash", "移到垃圾桶", true, None::<&str>)?,
                ],
            )?,
            &Submenu::with_items(app, "視窗", true, &[&Std::minimize(app, Some("縮到最小"))?, &Std::maximize(app, Some("縮放"))?])?,
        ],
    )?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, e| {
        // ⌘Z in the settings window should undo a setting, not the half-made picks in the main window
        let there = app.get_webview_window(crate::prefs::WINDOW).is_some_and(|w| w.is_focused().unwrap_or(false));
        // The main window keeps its selection when it is closed. Show what would be trashed instead of trashing it unseen
        if e.id() == "trash" && app.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true)) {
            let _ = crate::emerge(app);
            return;
        }
        let _ = app.emit(if there { "settings-menu" } else { "menu" }, e.id().as_ref());
    });
    Ok(())
}
