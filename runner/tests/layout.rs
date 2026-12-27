#[allow(dead_code)]
mod common;

use astroport_run::layout::{
    find_fonts, install_libs, link_app0, link_fonts, link_pipeline_cache, link_saves,
    place_outputs, NOTO_FONTS,
};
use common::{fake_dump, fake_install, temp_dir};
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[test]
fn app0_links_every_dump_entry_but_sce_module() {
    let root = temp_dir("app0");
    let dump = fake_dump(&root.join("[DL] Astro Bot"), "01.019.000", b"elf", &[]);
    let run = root.join("run");
    let app0 = run.join("app0");
    fs::create_dir_all(&app0).unwrap();
    symlink(dump.join("args.txt"), app0.join("args.txt")).unwrap();
    symlink(dump.join("data"), app0.join("old-data")).unwrap();
    link_app0(&dump, &run).unwrap();

    for name in ["eboot.bin", "data", "sce_sys", "param.sfx"] {
        assert_eq!(fs::read_link(app0.join(name)).unwrap(), dump.join(name));
    }
    assert!(app0.join("old-data").symlink_metadata().is_err());
    assert!(app0.join("sce_module").symlink_metadata().unwrap().is_dir());
    let args = app0.join("args.txt");
    assert!(args.symlink_metadata().unwrap().is_file());
    assert_eq!(
        fs::read(&args).unwrap(),
        fs::read(dump.join("args.txt")).unwrap()
    );
    fs::write(&args, b"private arguments").unwrap();
    assert_eq!(
        fs::read(dump.join("args.txt")).unwrap(),
        b"-package -sequence product"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sce_module_link_is_replaced_not_followed() {
    let root = temp_dir("app0-module-link");
    let modules = [
        ("libc.prx", b"libc".to_vec()),
        ("libkernel.prx", b"kernel".to_vec()),
    ];
    let dump = fake_dump(&root.join("dump"), "01.019.000", b"elf", &modules);
    let run = root.join("run");
    let dest = run.join("app0/sce_module");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    symlink(dump.join("sce_module"), &dest).unwrap();
    link_app0(&dump, &run).unwrap();

    assert!(dest.symlink_metadata().unwrap().is_dir());
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    assert_eq!(
        fs::read_dir(dump.join("sce_module")).unwrap().count(),
        modules.len()
    );
    for (name, bytes) in modules {
        assert_eq!(fs::read(dump.join("sce_module").join(name)).unwrap(), bytes);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn forwarders_replace_the_anyps5_graphics_libraries() {
    let root = temp_dir("forwarders");
    let install = fake_install(&root.join("install"));
    let run = root.join("run");
    assert_eq!(install_libs(&install, &run).unwrap(), 8);
    let libs = run.join("libs");
    assert_eq!(
        fs::read_to_string(libs.join("libSceAgc.prx")).unwrap(),
        "forwarder libSceAgc.prx"
    );
    assert_eq!(
        fs::read_to_string(libs.join("libkernel.prx")).unwrap(),
        "anyps5 libkernel.prx"
    );
    // The same folder without AnyPS5's own copy.
    fs::remove_file(install.join("anyps5/libs/libSceAgc.prx")).unwrap();
    assert_eq!(install_libs(&install, &run).unwrap(), 8);
    assert_eq!(
        fs::read_to_string(libs.join("libSceAgc.prx")).unwrap(),
        "forwarder libSceAgc.prx"
    );
    for name in ["libAstroportHost.prx", "libkyty_renderer.so", "libastroport_bridge.so", "libSceVideoOut.prx"] {
        assert!(libs.join(name).is_file(), "missing {name}");
    }
    fs::remove_file(install.join("anyps5/libs/libAstroportHost.prx")).unwrap();
    assert!(install_libs(&install, &run).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_dlss_runtime_of_an_earlier_version_goes() {
    let root = temp_dir("old-dlss");
    let install = fake_install(&root.join("install"));
    let run = root.join("run");
    let stale = run.join("libs/libnvidia-ngx-dlss.so.1");
    fs::create_dir_all(stale.parent().unwrap()).unwrap();
    fs::write(&stale, b"old dlss").unwrap();
    assert_eq!(install_libs(&install, &run).unwrap(), 8);
    assert!(!stale.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn replaced_file_keeps_the_old_inode_alive() {
    let root = temp_dir("old-inode");
    let install = fake_install(&root.join("install"));
    let run = root.join("run");
    install_libs(&install, &run).unwrap();
    let dest = run.join("libs/libc.prx");
    let mut old = File::open(&dest).unwrap();
    let source = install.join("anyps5/libs/libc.prx");
    fs::write(&source, b"new libc").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o751)).unwrap();

    install_libs(&install, &run).unwrap();
    let mut bytes = Vec::new();
    old.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"anyps5 libc.prx");
    assert_eq!(fs::read(&dest).unwrap(), b"new libc");
    assert_eq!(dest.metadata().unwrap().permissions().mode() & 0o777, 0o751);
    assert!(fs::read_dir(run.join("libs")).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".astroport-tmp")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stale_libs_are_removed() {
    let root = temp_dir("stale-libs");
    let install = fake_install(&root.join("install"));
    let run = root.join("run");
    let stale = run.join("libs/old.prx");
    fs::create_dir_all(stale.parent().unwrap()).unwrap();
    fs::write(&stale, b"old lib").unwrap();
    install_libs(&install, &run).unwrap();
    assert!(!stale.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn fonts_found_under_nested_roots() {
    let root = temp_dir("nested-fonts");
    let roots = [root.join("first"), root.join("second")];
    let expected: Vec<PathBuf> = NOTO_FONTS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let nested = roots[i % 2].join("nested/fonts");
            fs::create_dir_all(&nested).unwrap();
            let path = nested.join(name);
            fs::write(&path, b"").unwrap();
            path
        })
        .collect();
    fs::write(roots[1].join(NOTO_FONTS[0]), b"duplicate").unwrap();
    let fonts = find_fonts(&roots).unwrap();
    assert_eq!(fonts, expected);
    let run = root.join("run");
    link_fonts(&fonts, &run).unwrap();
    link_fonts(&fonts, &run).unwrap();
    let links = run.join("anyps5-fonts");
    assert_eq!(fs::read_dir(&links).unwrap().count(), 24);
    for (name, path) in NOTO_FONTS.iter().zip(expected) {
        assert_eq!(fs::read_link(links.join(name)).unwrap(), path);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_unreadable_font_folder_is_skipped() {
    let root = temp_dir("unreadable-fonts");
    for name in NOTO_FONTS {
        fs::write(root.join(name), b"").unwrap();
    }
    let private = root.join("private");
    fs::create_dir(&private).unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    let found = find_fonts(std::slice::from_ref(&root)).map(|fonts| fonts.len());
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(found.unwrap(), NOTO_FONTS.len());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_fonts_name_them() {
    let root = temp_dir("missing-fonts");
    for name in NOTO_FONTS {
        if name != "NotoSansCJK-Bold.ttc" {
            fs::write(root.join(name), b"").unwrap();
        }
    }
    let error = find_fonts(std::slice::from_ref(&root)).unwrap_err();
    assert_eq!(error.category, "unsupported");
    assert_eq!(
        error.message,
        "Install the Noto fonts (missing: NotoSansCJK-Bold.ttc)."
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn saves_are_seeded_and_linked() {
    let root = temp_dir("saves");
    let data = root.join("data");
    let run = root.join("run");
    fs::create_dir_all(run.join("_sd_mem")).unwrap();
    link_saves(&data, &run).unwrap();
    assert!(data.join("saves/_sd/sce_sdmemory").is_dir());
    assert!(run.join("data").symlink_metadata().unwrap().is_dir());
    for name in ["_sd", "_sd_mem", "_trophy"] {
        assert_eq!(
            fs::read_link(run.join(name)).unwrap(),
            data.join("saves").join(name)
        );
    }
    link_saves(&data, &run).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn real_save_folder_with_files_stops() {
    let root = temp_dir("save-conflict");
    let data = root.join("data");
    let run = root.join("run");
    let slot = run.join("_sd_mem/u268435456/slot0.bin");
    fs::create_dir_all(slot.parent().unwrap()).unwrap();
    fs::write(&slot, b"saved game").unwrap();

    let error = link_saves(&data, &run).unwrap_err();
    assert_eq!(error.category, "conflict");
    assert_eq!(
        error.message,
        format!(
            "{} holds files. Move them into {} and build again.",
            run.join("_sd_mem").display(),
            data.join("saves/_sd_mem").display()
        )
    );
    assert_eq!(fs::read(&slot).unwrap(), b"saved game");
    fs::remove_dir_all(root).unwrap();
}

/// An older build with a cache of its own: its pipeline journal holds `journal`.
fn build_with_cache(build: &Path, journal: &[u8]) -> PathBuf {
    let cache = build.join("_PipelineCache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(build.join("build.json"), b"{}").unwrap();
    fs::write(cache.join("PPSA21567.pipelines.journal"), journal).unwrap();
    fs::write(cache.join("PPSA21567.bin"), b"driver cache").unwrap();
    cache
}

#[test]
fn a_new_build_goes_on_with_the_compiled_shaders() {
    let root = temp_dir("cache");
    let data = root.join("data");
    let builds = root.join("PPSA21567");
    let played = build_with_cache(&builds.join("1.019-0a1b2c3d"), b"a long journal");
    fs::write(played.join("notes.txt"), b"not a cache file").unwrap();
    // Longer, but last played before `played`, so perhaps with another driver.
    let older = build_with_cache(&builds.join("1.019-0a1b2c3d-2"), b"a much longer journal");
    fs::File::options()
        .write(true)
        .open(older.join("PPSA21567.bin"))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    // Not a build of ours: no build.json.
    let foreign = build_with_cache(&builds.join("Kyty"), b"the longest journal of all");
    fs::remove_file(foreign.with_file_name("build.json")).unwrap();
    let before = fs::read_dir(&played).unwrap().count();

    let run = builds.join("1.019-0a1b2c3d-3");
    link_pipeline_cache(&data, &run).unwrap();
    let shared = data.join("cache/_PipelineCache");
    assert_eq!(fs::read_link(run.join("_PipelineCache")).unwrap(), shared);
    let journal = shared.join("PPSA21567.pipelines.journal");
    assert_eq!(fs::read(&journal).unwrap(), b"a long journal");
    assert_eq!(
        fs::read(shared.join("PPSA21567.bin")).unwrap(),
        b"driver cache"
    );
    assert!(!shared.join("notes.txt").exists());
    // Only the finished copy is left beside it, and the old build can still be played.
    assert_eq!(fs::read_dir(data.join("cache")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(&played).unwrap().count(), before);

    // What the new build adds reaches the build after it, and never the old one.
    fs::write(&journal, b"new").unwrap();
    let next = builds.join("1.019-0a1b2c3d-4");
    link_pipeline_cache(&data, &next).unwrap();
    link_pipeline_cache(&data, &next).unwrap();
    assert_eq!(
        fs::read(next.join("_PipelineCache/PPSA21567.pipelines.journal")).unwrap(),
        b"new"
    );
    assert_eq!(
        fs::read(played.join("PPSA21567.pipelines.journal")).unwrap(),
        b"a long journal"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_folder_built_again_keeps_its_own_compiled_shaders() {
    let root = temp_dir("cache-in-place");
    let run = root.join("builds/run");
    let cache = build_with_cache(&run, b"journal");
    link_pipeline_cache(&root.join("data"), &run).unwrap();
    assert!(cache.symlink_metadata().unwrap().is_dir());
    assert_eq!(
        fs::read(cache.join("PPSA21567.pipelines.journal")).unwrap(),
        b"journal"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_cache_that_cannot_be_copied_does_not_stop_the_build() {
    let root = temp_dir("cache-taken");
    let data = root.join("data");
    let builds = root.join("builds");
    build_with_cache(&builds.join("old"), b"journal");
    // Someone else's file is in the way: the copy never replaces a folder that holds anything.
    let notes = data.join("cache/_PipelineCache/notes.txt");
    fs::create_dir_all(notes.parent().unwrap()).unwrap();
    fs::write(&notes, b"mine").unwrap();
    let run = builds.join("new");
    link_pipeline_cache(&data, &run).unwrap();
    assert_eq!(fs::read_dir(run.join("_PipelineCache")).unwrap().count(), 1);
    assert_eq!(fs::read(&notes).unwrap(), b"mine");
    assert_eq!(fs::read_dir(data.join("cache")).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn place_outputs_moves_and_prunes_guest_modules() {
    let root = temp_dir("outputs");
    let out = root.join("out");
    let run = root.join("run");
    let modules = "app0/sce_module";
    let stale = run.join(modules).join("old.prx.guest.prx");
    fs::create_dir_all(out.join(modules)).unwrap();
    fs::create_dir_all(run.join(modules)).unwrap();
    fs::write(&stale, b"stale module").unwrap();
    let paths = [
        "AstroBot",
        "AstroBot.registry.json",
        "app0/sce_module/libc.prx.guest.prx",
    ];
    for path in paths {
        fs::write(out.join(path), path).unwrap();
    }

    place_outputs(&out, &run).unwrap();
    for path in paths {
        assert_eq!(fs::read_to_string(run.join(path)).unwrap(), path);
        assert!(!out.join(path).exists());
    }
    assert!(!stale.exists());
    assert_eq!(fs::read_dir(out.join(modules)).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
}
