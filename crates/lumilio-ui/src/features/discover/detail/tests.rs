use gpui::TestAppContext;
use lumilio_core::{GalleryImage, ProjectLinks, SideSupport, VersionFile};

use super::*;

#[test]
fn sizes_read_naturally() {
    assert_eq!(size_label(37), "37 B");
    assert_eq!(size_label(2048), "2 KB");
    assert_eq!(size_label(1_500_000), "1.4 MB");
    assert_eq!(size_label(3 * 1024 * 1024 * 1024), "3.0 GB");
}

fn translated(text: &str) -> lumilio_core::TranslatedDocument {
    lumilio_core::TranslatedDocument {
        text: text.into(),
        partial: false,
    }
}

fn shows_translation(view: &gpui::Entity<ProjectDetailView>, cx: &gpui::VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.shown_translation().is_some())
}

#[gpui::test]
fn translation_requires_the_setting_and_a_click_and_ignores_disabled_late_results(
    cx: &mut TestAppContext,
) {
    let (view, cx, seen) = mount(cx, None, detail());
    assert!(cx.debug_bounds("detail-translate").is_none());
    view.update(cx, |view, cx| view.set_translation_enabled(true, cx));
    cx.run_until_parked();
    assert!(
        seen.borrow().is_empty(),
        "enabling does not translate a body"
    );
    let button = cx.debug_bounds("detail-translate").unwrap();
    let install = cx.debug_bounds("detail-install").unwrap();
    assert!(
        button.origin.x + button.size.width <= install.origin.x,
        "translation toggle precedes install"
    );
    assert!(
        (f32::from(button.origin.y) - f32::from(install.origin.y)).abs() < 1.5,
        "translation belongs to the same header action row"
    );
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    let request = match seen.borrow().last().unwrap() {
        DetailIntent::Translate {
            source,
            project,
            original,
            format,
            request,
        } => {
            assert_eq!(source, lumilio_core::DEFAULT_SOURCE);
            assert_eq!(project, "P");
            assert_eq!(original, "# Hello");
            assert_eq!(*format, lumilio_core::TextFormat::Markdown);
            *request
        }
        _ => panic!("translation button must emit translation intent"),
    };
    view.update(cx, |view, cx| {
        view.set_translation(request, Ok(translated("<p>中文</p>")), cx)
    });
    assert!(shows_translation(&view, cx));
    view.read_with(cx, |view, _| assert_eq!(view.title(), "Cool"));
    cx.run_until_parked();
    let bounds = cx.debug_bounds("detail-translate").unwrap();
    cx.simulate_mouse_move(
        gpui::point(gpui::px(0.), gpui::px(0.)),
        None,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    cx.update(|window, cx| {
        let color = crate::theme::Body::current(cx).orange;
        let scale = window.scale_factor();
        assert!(
            window
                .painted_quads()
                .iter()
                .any(|quad| (quad.background.as_solid() == Some(color)
                    || quad.background.as_solid() == Some(crate::theme::nudge(color)))
                    && (quad.bounds.origin.x.0 / scale - f32::from(bounds.origin.x)).abs() < 1.5),
            "enabled translation toggle uses the theme accent, including its hover shade"
        );
    });
    let button = cx.debug_bounds("detail-translate").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    assert!(!shows_translation(&view, cx));
    cx.run_until_parked();
    let button = cx.debug_bounds("detail-translate").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    let pending = view.read_with(cx, |view, _| view.translation_request().unwrap());
    view.update(cx, |view, cx| {
        view.set_translation_enabled(false, cx);
        view.set_translation(pending, Ok(translated("late")), cx);
    });
    assert!(!shows_translation(&view, cx));
    view.read_with(cx, |view, _| assert!(view.translation_request().is_none()));
}

#[gpui::test]
fn an_html_body_is_sent_as_html(cx: &mut TestAppContext) {
    let mut html = detail();
    html.project.body = "<p>Hello</p>".into();
    html.project.body_format = lumilio_core::TextFormat::Html;
    let (view, cx, seen) = mount(cx, None, html);
    view.update(cx, |view, cx| view.set_translation_enabled(true, cx));
    cx.run_until_parked();
    let button = cx.debug_bounds("detail-translate").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    assert!(matches!(
        seen.borrow().last(),
        Some(DetailIntent::Translate { format, .. }) if *format == lumilio_core::TextFormat::Html
    ));
}

#[gpui::test]
fn detail_summary_uses_mcim_without_mutating_original_and_rejects_old_settings_results(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = mount(cx, None, detail());
    view.update(cx, |view, cx| view.set_translation_enabled(true, cx));
    let asked = view.read_with(cx, |view, _| view.summary_query().unwrap());
    assert_eq!(asked.source, lumilio_core::DEFAULT_SOURCE);
    view.update(cx, |view, cx| {
        view.set_summary_translation(&asked, Some("中文简介".into()), cx)
    });
    view.read_with(cx, |view, _| {
        let DetailState::Ready(detail) = view.state() else {
            panic!("ready")
        };
        assert_eq!(view.summary_text(&detail.project), "中文简介");
        assert_eq!(detail.project.description, "summary");
    });
    assert!(
        !shows_translation(&view, cx),
        "summary does not opt the body into translation"
    );
    view.update(cx, |view, cx| {
        view.set_translation_enabled(false, cx);
        view.set_translation_enabled(true, cx);
        view.set_summary_translation(&asked, Some("late".into()), cx);
    });
    view.read_with(cx, |view, _| {
        let DetailState::Ready(detail) = view.state() else {
            panic!("ready")
        };
        assert_eq!(view.summary_text(&detail.project), "summary");
    });
}

#[test]
fn dates_are_days_or_nothing() {
    assert_eq!(date_label("2024-01-05T10:00:00Z"), "2024-01-05");
    assert_eq!(date_label("soon"), "");
    assert_eq!(date_label(""), "");
}

#[test]
fn version_lists_fold_after_three() {
    let v = |n: &[&str]| n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(versions_label(&v(&["1.21"])), "1.21");
    assert_eq!(
        versions_label(&v(&["1.21", "1.20", "1.19"])),
        "1.21, 1.20, 1.19"
    );
    assert_eq!(
        versions_label(&v(&["1.21", "1.20", "1.19", "1.18", "1.17"])),
        "1.21, 1.20, 1.19 +2"
    );
    assert_eq!(versions_label(&[]), "");
}

pub(crate) fn detail() -> ProjectDetail {
    ProjectDetail {
        project: Project {
            id: "P".to_owned(),
            slug: "cool".to_owned(),
            title: "Cool".to_owned(),
            description: "summary".to_owned(),
            body: "# Hello".to_owned(),
            kind: ProjectKind::Mod,
            categories: vec!["magic".to_owned()],
            loaders: vec!["fabric".to_owned()],
            downloads: 10,
            followers: Some(2),
            published: String::new(),
            updated: "2026-01-01T00:00:00Z".to_owned(),
            client_side: SideSupport::Required,
            server_side: SideSupport::Unsupported,
            license: Some("MIT".to_owned()),
            links: ProjectLinks::default(),
            gallery: vec![GalleryImage {
                url: "https://cdn.example/a.png".to_owned(),
                full_url: "https://cdn.example/a-full.png".to_owned(),
                title: "A".to_owned(),
                description: String::new(),
                featured: true,
                ordering: 0,
                created: "2026-01-02T00:00:00Z".to_owned(),
            }],
            icon_url: None,
            game_versions: vec!["1.21".to_owned()],
            page_url: "https://modrinth.com/mod/cool".to_owned(),
            manual_download: false,
            body_format: lumilio_core::TextFormat::Markdown,
        },
        versions: vec![Version {
            id: "v1".to_owned(),
            project_id: "P".to_owned(),
            name: "Cool 1".to_owned(),
            number: "1".to_owned(),
            channel: ReleaseChannel::Release,
            game_versions: vec!["1.21".to_owned()],
            loaders: vec!["fabric".to_owned()],
            published: "2026-01-01T00:00:00Z".to_owned(),
            files: vec![VersionFile {
                url: "https://cdn.example/a.jar".to_owned(),
                filename: "a.jar".to_owned(),
                primary: true,
                size: 2048,
                sha1: None,
                download_page: None,
            }],
            dependencies: Vec::new(),
            downloads: 5,
            changelog: String::new(),
            changelog_format: lumilio_core::TextFormat::Markdown,
        }],
        owner: Some("someone".to_owned()),
        source: lumilio_core::DEFAULT_SOURCE.to_owned(),
        source_name: "Modrinth".to_owned(),
    }
}

#[gpui::test]
fn each_tab_shows_its_own_content_and_versions_install_what_was_chosen(cx: &mut TestAppContext) {
    use std::cell::RefCell;
    cx.update(gpui_component::init);
    let seen: Rc<RefCell<Vec<DetailIntent>>> = Rc::default();
    let sink = seen.clone();
    let (view, cx) = cx.add_window_view(|_, _| {
        ProjectDetailView::new(
            "cool",
            "https://modrinth.com/mod/cool",
            Rc::new(move |intent, _, _| sink.borrow_mut().push(intent)),
        )
    });
    view.update(cx, |view, cx| {
        view.set_target(
            Some(InstallTarget {
                name: "Pack".to_owned(),
                game_version: "1.21".to_owned(),
                loader: Loader::Fabric,
            }),
            cx,
        );
        view.set_state(DetailState::Ready(Box::new(detail())), cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("detail-description").is_some());
    assert!(cx.debug_bounds("detail-versions").is_none());

    view.update(cx, |view, cx| view.select_tab(1, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("detail-versions").is_some(), "versions tab");
    assert!(cx.debug_bounds("detail-description").is_none());

    // Saving the listed version as a file asks for exactly that version.
    let save = cx
        .debug_bounds("detail-version-save-0")
        .expect("a version can be saved as a file");
    cx.simulate_click(save.center(), gpui::Modifiers::none());
    assert!(matches!(
        seen.borrow().last(),
        Some(DetailIntent::SaveAs { version_id, file_name, .. })
            if version_id == "v1" && file_name == "a.jar"
    ));

    view.update(cx, |view, cx| view.select_tab(2, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("detail-gallery").is_some(), "gallery tab");
    assert!(cx.debug_bounds("detail-versions").is_none());
    assert!(cx.debug_bounds("detail-sidebar").is_none(), "no sidebar");
}

fn mount(
    cx: &mut TestAppContext,
    target: Option<InstallTarget>,
    detail: ProjectDetail,
) -> (
    gpui::Entity<ProjectDetailView>,
    &mut gpui::VisualTestContext,
    Rc<std::cell::RefCell<Vec<DetailIntent>>>,
) {
    cx.update(gpui_component::init);
    let seen: Rc<std::cell::RefCell<Vec<DetailIntent>>> = Rc::default();
    let sink = seen.clone();
    let (view, cx) = cx.add_window_view(|_, _| {
        ProjectDetailView::new(
            "cool",
            "https://modrinth.com/mod/cool",
            Rc::new(move |intent, _, _| sink.borrow_mut().push(intent)),
        )
    });
    view.update(cx, |view, cx| {
        view.set_target(target, cx);
        view.set_state(DetailState::Ready(Box::new(detail)), cx);
    });
    cx.run_until_parked();
    (view, cx, seen)
}

fn game() -> Option<InstallTarget> {
    Some(InstallTarget {
        name: "Pack".to_owned(),
        game_version: "1.21".to_owned(),
        loader: Loader::Fabric,
    })
}

#[test]
fn filters_admit_a_version_that_passes_every_filter_that_is_on() {
    let v = detail().versions.remove(0);
    let mut filters = VersionFilters::default();
    assert!(filters.admits(&v) && !filters.active());
    filters.channels = vec![ReleaseChannel::Beta];
    assert!(!filters.admits(&v));
    filters.channels = vec![ReleaseChannel::Beta, ReleaseChannel::Release];
    filters.game_versions = vec!["1.20".to_owned(), "1.21".to_owned()];
    filters.platforms = vec!["fabric".to_owned()];
    assert!(filters.admits(&v), "any one of each list is enough");
    filters.platforms = vec!["forge".to_owned()];
    assert!(!filters.admits(&v));
}

#[gpui::test]
fn the_gallery_tab_only_exists_with_images(cx: &mut TestAppContext) {
    let mut bare = detail();
    bare.project.gallery.clear();
    let (view, cx, _) = mount(cx, None, bare);
    view.read_with(cx, |view, _| assert_eq!(view.tabs(), ["介绍", "版本"]));
}

#[gpui::test]
fn coming_from_a_game_starts_the_versions_filtered_to_it(cx: &mut TestAppContext) {
    let (view, cx, _) = mount(cx, game(), detail());
    view.read_with(cx, |view, _| {
        assert_eq!(view.filters().game_versions, ["1.21"]);
        assert_eq!(view.filters().platforms, ["fabric"]);
    });
    // The person's own change sticks: clearing does not bring the game back.
    view.update(cx, |view, cx| {
        view.filter_versions(|filters| filters.game_versions.clear(), cx)
    });
    view.update(cx, |view, cx| view.set_target(game(), cx));
    view.read_with(cx, |view, _| {
        assert!(view.filters().game_versions.is_empty())
    });
}

#[gpui::test]
fn browsing_with_an_active_game_filters_the_versions_to_it(cx: &mut TestAppContext) {
    let mut versions = detail();
    let mut other_game = versions.versions[0].clone();
    other_game.id = "v2".to_owned();
    other_game.game_versions = vec!["1.20.1".to_owned()];
    let mut other_loader = versions.versions[0].clone();
    other_loader.id = "v3".to_owned();
    other_loader.loaders = vec!["forge".to_owned()];
    versions.versions.extend([other_game, other_loader]);

    let (view, cx, _) = mount(cx, game(), versions);
    view.update(cx, |view, cx| view.select_tab(1, cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.filters().game_versions, ["1.21"]);
        assert_eq!(view.filters().platforms, ["fabric"]);
        let DetailState::Ready(detail) = view.state() else {
            panic!("detail loaded");
        };
        let shown: Vec<_> = detail
            .versions
            .iter()
            .filter(|version| view.filters().admits(version))
            .map(|version| version.id.as_str())
            .collect();
        assert_eq!(shown, ["v1"]);
    });

    // Untouched defaults follow another active game.
    let mut other = game().unwrap();
    other.game_version = "1.20.1".to_owned();
    other.loader = Loader::Forge;
    view.update(cx, |view, cx| view.set_target(Some(other), cx));
    view.read_with(cx, |view, _| {
        assert_eq!(view.filters().game_versions, ["1.20.1"]);
        assert_eq!(view.filters().platforms, ["forge"]);
    });

    // The person can change and clear the filters; those choices stay.
    view.update(cx, |view, cx| {
        view.filter_versions(
            |filters| {
                filters.game_versions = vec!["1.21".to_owned()];
                filters.platforms.clear();
            },
            cx,
        );
        view.select_tab(0, cx);
        view.select_tab(1, cx);
        view.set_target(game(), cx);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.filters().game_versions, ["1.21"]);
        assert!(view.filters().platforms.is_empty());
    });
    view.update(cx, |view, cx| {
        view.filter_versions(|filters| filters.game_versions.clear(), cx);
        view.set_state(DetailState::Ready(Box::new(detail())), cx);
        view.set_target(None, cx);
        view.set_target(game(), cx);
    });
    view.read_with(cx, |view, _| assert!(!view.filters().active()));
}

#[gpui::test]
fn no_active_game_or_a_modpack_starts_the_versions_unfiltered(cx: &mut TestAppContext) {
    let mut pack = detail();
    pack.project.kind = ProjectKind::Modpack;
    let (view, cx, _) = mount(cx, game(), pack);
    view.read_with(cx, |view, _| assert!(!view.filters().active()));
    view.update(cx, |view, cx| {
        view.set_target(None, cx);
        view.set_state(DetailState::Ready(Box::new(detail())), cx);
    });
    view.read_with(cx, |view, _| assert!(!view.filters().active()));
    assert!(cx.debug_bounds("detail-actions-primary-menu").is_none());
}

#[gpui::test]
fn an_installed_project_offers_switching_and_the_installed_version_is_marked(
    cx: &mut TestAppContext,
) {
    let mut two = detail();
    let mut newer = two.versions[0].clone();
    newer.id = "v2".to_owned();
    newer.number = "2".to_owned();
    newer.published = "2026-02-01T00:00:00Z".to_owned();
    two.versions.insert(0, newer);
    let (view, cx, seen) = mount(cx, game(), two);
    view.update(cx, |view, cx| {
        let mut have = std::collections::BTreeMap::new();
        have.insert(
            "P".to_owned(),
            lumilio_core::InstalledProject {
                file_name: "a.jar".to_owned(),
                version_id: "v1".to_owned(),
                update: None,
            },
        );
        view.set_installed(have, cx);
        view.select_tab(1, cx);
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| view.select_tab(0, cx));
    cx.run_until_parked();
    // The installed state offers no write through the main button.
    let main = cx.debug_bounds("detail-install").expect("the main button");
    cx.simulate_click(main.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    let label = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |view, _| {
            let DetailState::Ready(detail) = view.state() else {
                panic!("detail loaded");
            };
            view.install_label(&detail.project, &view.primary(&detail.project))
        })
    };
    assert_eq!(label(cx), "已安装");
    assert!(cx.debug_bounds("detail-description").is_some());
    assert!(seen.borrow().is_empty());

    // The adjacent menu reinstalls exactly the installed version, not v2.
    let choose = |cx: &mut gpui::VisualTestContext, entry: &'static str| {
        let dropdown = cx
            .debug_bounds("detail-actions-primary-menu")
            .expect("installed actions");
        cx.simulate_click(dropdown.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        let item = cx.debug_bounds(entry).expect("menu entry");
        cx.simulate_click(item.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    };
    choose(cx, "menu-entry-0");
    assert_eq!(
        seen.borrow().as_slice(),
        [DetailIntent::Reinstall {
            file_name: "a.jar".to_owned(),
            version_id: "v1".to_owned(),
            title: "Cool".to_owned(),
        }]
    );

    // Switching opens the versions without installing anything else.
    choose(cx, "menu-entry-1");
    assert!(
        cx.debug_bounds("detail-versions").is_some(),
        "switch version goes to the list"
    );
    assert_eq!(seen.borrow().len(), 1);

    // An update remains the main action; an unknown current version cannot
    // be reinstalled.
    view.update(cx, |view, cx| {
        let mut installed = view.installed.clone();
        let have = installed.get_mut("P").unwrap();
        have.version_id = "missing".to_owned();
        have.update = Some("v2".to_owned());
        view.set_installed(installed, cx);
    });
    cx.run_until_parked();
    assert_eq!(label(cx), "更新");
    choose(cx, "menu-entry-0");
    assert_eq!(seen.borrow().len(), 1);
}

#[gpui::test]
fn a_modpack_installs_the_version_chosen_in_its_list(cx: &mut TestAppContext) {
    let mut pack = detail();
    pack.project.kind = ProjectKind::Modpack;
    let mut newer = pack.versions[0].clone();
    newer.id = "v2".to_owned();
    newer.number = "2".to_owned();
    newer.published = "2026-02-01T00:00:00Z".to_owned();
    pack.versions.insert(0, newer);
    let (view, cx, seen) = mount(cx, None, pack);
    view.update(cx, |view, cx| view.select_tab(1, cx));
    cx.run_until_parked();

    // Each row installs its own version as a new game, not the newest.
    for selector in ["detail-version-install-0", "detail-version-install-1"] {
        let key = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector}: each version has an install key"));
        cx.simulate_click(key.center(), gpui::Modifiers::none());
    }
    let mut asked: Vec<String> = seen
        .borrow()
        .iter()
        .filter_map(|intent| match intent {
            DetailIntent::Install { version_id, .. } => version_id.clone(),
            _ => None,
        })
        .collect();
    asked.sort();
    assert_eq!(asked, ["v1", "v2"]);
}

/// Not a check: prints the per-frame cost of a long description.
/// `cargo nextest run -p lumilio-ui detail_frame_cost --ignored --no-capture`
#[gpui::test]
#[ignore = "a measurement, not a check"]
fn detail_frame_cost_of_a_long_description(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let (view, cx) = cx.add_window_view(|_, _| {
        ProjectDetailView::new(
            "cool",
            "https://modrinth.com/mod/cool",
            Rc::new(|_, _, _| {}),
        )
    });
    let mut detail = detail();
    detail.project.body = (0..120)
        .map(|n| {
            format!(
                "## Section {n}\n\nSome **bold** and _italic_ text with a [link](https://example.com) \
                 and `code`, long enough to wrap across a couple of lines in the window.\n\n\
                 - first item\n- second item\n- third item\n"
            )
        })
        .collect::<String>();
    view.update(cx, |view, cx| {
        view.set_state(DetailState::Ready(Box::new(detail)), cx);
    });
    cx.run_until_parked();
    let frames = 30;
    let start = std::time::Instant::now();
    for _ in 0..frames {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    eprintln!(
        "detail frame: {:?} each over {frames} frames",
        start.elapsed() / frames
    );
}

#[gpui::test]
fn a_project_opened_after_installed_is_known_sees_what_the_game_has(cx: &mut TestAppContext) {
    use lumilio_core::{InstalledProject, InstanceRecord, InstanceSettings};

    use crate::features::discover::Discover;
    use crate::features::discover::model::{DiscoverQuery, SearchStatus};
    use crate::live::library_card;

    cx.update(gpui_component::init);
    let (page, cx) = cx.add_window_view(|_, _| Discover::new(None));
    page.update(cx, |page, cx| {
        let record = InstanceRecord {
            id: "fab".into(),
            name: "fab".into(),
            game_version: "1.21.1".into(),
            loader: Loader::Fabric,
            loader_version: None,
            favorite: false,
            created_at: 1,
            last_played: None,
            play_seconds: 0,
            installed: false,
            settings: InstanceSettings::default(),
            source_project: None,
        };
        page.set_inputs(
            vec![library_card(&record, 1)],
            Some("fab".into()),
            false,
            cx,
        );
        page.edit_state(
            |state| {
                state.query = DiscoverQuery::new(ProjectKind::Mod);
                state.search = SearchStatus::Done { total: 0 };
                state.installed.insert(
                    "P".into(),
                    InstalledProject {
                        file_name: "cool.jar".into(),
                        version_id: "v1".into(),
                        update: None,
                    },
                );
            },
            cx,
        );
    });
    let opened = page.update(cx, |page, cx| {
        page.open_project(
            ProjectKind::Mod,
            lumilio_core::DEFAULT_SOURCE.into(),
            "cool".into(),
            cx,
        )
    });
    opened.view.update(cx, |view, cx| {
        let mut project = detail();
        project.project.kind = ProjectKind::ResourcePack;
        view.set_state(DetailState::Ready(Box::new(project)), cx);
    });
    opened.view.read_with(cx, |view, _| {
        assert_eq!(view.filters().game_versions, ["1.21.1"]);
        assert!(
            view.filters().platforms.is_empty(),
            "only mods filter by loader"
        );
    });
    opened.view.read_with(cx, |view, _| {
        assert!(
            view.installed.contains_key("P"),
            "a detail opened after the installed list was read should know the game already has the project"
        );
    });
}
