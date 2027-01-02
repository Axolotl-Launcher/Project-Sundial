// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::{
    DownloadSource, SettingsCommandError, SettingsRequest, SettingsSnapshot, SourcePreference,
};
use axlauncher_scheduler::UiKey;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Disableable, Entity, IndexPath, IntoElement,
    Label, QuietSwitch, SelectEvent, SelectItem, SelectState, SharedString, Window, compact_select,
    library, v_flex,
};

use crate::i18n::tr;

use super::RootView;

const FALLEN_PROXY: UiKey = "settings.fallen-proxy";
const DOH: UiKey = "settings.doh";
const DOWNLOAD_SOURCE_METADATA: UiKey = "settings.download-source.metadata";
const DOWNLOAD_SOURCE_FILES: UiKey = "settings.download-source.files";
const DOWNLOAD_SOURCE_CONTENT: UiKey = "settings.download-source.content-files";
const DOWNLOAD_SOURCE_MAVEN: UiKey = "settings.download-source.maven-central";

fn download_source_key(source: DownloadSource) -> UiKey {
    match source {
        DownloadSource::MinecraftMetadata => DOWNLOAD_SOURCE_METADATA,
        DownloadSource::MinecraftFiles => DOWNLOAD_SOURCE_FILES,
        DownloadSource::MavenCentral => DOWNLOAD_SOURCE_MAVEN,
        DownloadSource::ContentFiles => DOWNLOAD_SOURCE_CONTENT,
    }
}

#[derive(Clone, Copy)]
pub(in crate::panel) struct SourceOption(SourcePreference, &'static str);

impl SelectItem for SourceOption {
    type Value = SourcePreference;

    fn title(&self) -> SharedString {
        self.1.into()
    }

    fn value(&self) -> &SourcePreference {
        &self.0
    }
}

fn source_options(cx: &App) -> Vec<SourceOption> {
    vec![
        SourceOption(SourcePreference::Auto, tr(cx, "settings.sources.automatic")),
        SourceOption(
            SourcePreference::MirrorPreferred,
            tr(cx, "settings.sources.mirror"),
        ),
        SourceOption(
            SourcePreference::OfficialOnly,
            tr(cx, "settings.sources.official"),
        ),
    ]
}

pub(in crate::panel) type SourceSelect = Entity<SelectState<Vec<SourceOption>>>;

fn current_source(source: DownloadSource, settings: Option<&SettingsSnapshot>) -> SourcePreference {
    settings.map_or(SourcePreference::default(), |settings| {
        settings.service_sources().preference(source)
    })
}

fn new_source_select(
    source: DownloadSource,
    settings: Option<&SettingsSnapshot>,
    window: &mut Window,
    cx: &mut App,
) -> SourceSelect {
    let value = current_source(source, settings);
    let options = source_options(cx);
    let index = options.iter().position(|option| option.0 == value);
    cx.new(|cx| SelectState::new(options, index.map(IndexPath::new), window, cx))
}

pub(in crate::panel) struct DownloadSources {
    pub(in crate::panel) metadata: SourceSelect,
    pub(in crate::panel) files: SourceSelect,
    pub(in crate::panel) content_files: SourceSelect,
    pub(in crate::panel) maven_central: SourceSelect,
    pub(in crate::panel) error: Option<String>,
}

impl DownloadSources {
    fn new(settings: Option<&SettingsSnapshot>, window: &mut Window, cx: &mut App) -> Self {
        Self {
            metadata: new_source_select(DownloadSource::MinecraftMetadata, settings, window, cx),
            files: new_source_select(DownloadSource::MinecraftFiles, settings, window, cx),
            content_files: new_source_select(DownloadSource::ContentFiles, settings, window, cx),
            maven_central: new_source_select(DownloadSource::MavenCentral, settings, window, cx),
            error: None,
        }
    }

    pub(super) fn refresh_language(&self, window: &mut Window, cx: &mut App) {
        for (_, select) in self.selectors() {
            refresh_source_options(select, window, cx);
        }
    }

    fn sync(
        &mut self,
        settings: Option<&SettingsSnapshot>,
        error: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (field, select) in self.selectors() {
            sync_select(select, current_source(field, settings), window, cx);
        }
        self.error = error;
    }

    fn selectors(&self) -> [(DownloadSource, &SourceSelect); 4] {
        [
            (DownloadSource::MinecraftMetadata, &self.metadata),
            (DownloadSource::MinecraftFiles, &self.files),
            (DownloadSource::MavenCentral, &self.maven_central),
            (DownloadSource::ContentFiles, &self.content_files),
        ]
    }
}

fn refresh_source_options(select: &SourceSelect, window: &mut Window, cx: &mut App) {
    select.update(cx, |state, cx| {
        state.set_items(source_options(cx), window, cx)
    });
}

fn sync_select(select: &SourceSelect, value: SourcePreference, window: &mut Window, cx: &mut App) {
    if select.read(cx).selected_value() == Some(&value) {
        return;
    }
    select.update(cx, |select, cx| {
        select.set_selected_value(&value, window, cx);
        cx.notify();
    });
}

impl RootView {
    pub(in crate::panel) fn new_download_sources(
        settings: Option<&SettingsSnapshot>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> DownloadSources {
        let sources = DownloadSources::new(settings, window, cx);
        for (field, select) in sources.selectors() {
            Self::watch_source(field, select, window, cx);
        }
        sources
    }

    fn watch_source(
        field: DownloadSource,
        select: &SourceSelect,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.subscribe_in(
            select,
            window,
            move |view, _, event, window, cx| match event {
                SelectEvent::Confirm(Some(value)) => {
                    view.save_download_source(field, *value, window, cx)
                }
                SelectEvent::Confirm(None) => (),
            },
        )
        .detach();
    }

    pub(in crate::panel) fn reload_sources(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.download_sources
            .sync(self.settings.as_ref(), None, window, cx);
    }

    fn save_download_source(
        &mut self,
        field: DownloadSource,
        value: SourcePreference,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(service) = self
            .settings_client
            .clone()
            .filter(|_| !self.settings_readonly())
        else {
            self.reload_sources(window, cx);
            return;
        };
        let request = SettingsRequest::DownloadSource(field, value);
        if current_source(field, self.settings.as_ref()) == value
            && self
                .settings
                .as_ref()
                .is_some_and(|saved| !request.would_change_preferences(saved))
        {
            self.reload_sources(window, cx);
            cx.notify();
            return;
        }

        self.submit_settings(
            download_source_key(field),
            service.submit(request),
            Self::apply_source_save,
            window,
            cx,
        );
    }

    pub(in crate::panel) fn save_fallen_proxy(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(service) = self
            .settings_client
            .clone()
            .filter(|_| !self.settings_readonly())
        else {
            return;
        };
        self.submit_settings(
            FALLEN_PROXY,
            service.submit(SettingsRequest::FallenProxy(enabled)),
            Self::apply_source_save,
            window,
            cx,
        );
    }

    pub(in crate::panel) fn save_doh(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(service) = self
            .settings_client
            .clone()
            .filter(|_| !self.settings_readonly())
        else {
            return;
        };
        self.submit_settings(
            DOH,
            service.submit(SettingsRequest::Doh(enabled)),
            Self::apply_source_save,
            window,
            cx,
        );
    }

    fn apply_source_save(
        &mut self,
        result: Result<(), SettingsCommandError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let error = result
            .err()
            .map(|error| format!("Could not save the source preference. {error}"));
        self.download_sources
            .sync(self.settings.as_ref(), error, window, cx);
        cx.notify();
    }

    pub(in crate::panel) fn set_settings(
        &mut self,
        settings: Option<SettingsSnapshot>,
        cx: &mut Context<'_, Self>,
    ) {
        let options = SettingsSnapshot::download_options(settings.as_ref());
        self.discover
            .update(cx, |view, cx| view.set_filter_options(options.clone(), cx));
        self.profile_creation.update(cx, |form, cx| {
            form.configure(self.paths.is_some(), options, cx)
        });
        #[cfg(feature = "dev-tools")]
        self.configure_download_debug(SettingsSnapshot::download_options(settings.as_ref()), cx);
        self.accounts.update(cx, |accounts, _| {
            accounts.configure_sign_in(settings.as_ref())
        });
        self.settings = settings;
        cx.notify();
    }
}

fn source_select(
    label: &'static str,
    id: &'static str,
    select: &SourceSelect,
    disabled: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    library::preference_row(
        Label::new(label).id(format!("{id}-label")).text_sm(),
        compact_select(select, disabled, cx)
            .id(id)
            .accessibility_label(label)
            .w_48(),
        cx,
    )
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/service_sources.rs"]
mod tests;

impl RootView {
    pub(in crate::panel) fn render_service_sources(
        &self,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let sources = &self.download_sources;
        let disabled = self.settings_readonly();
        library::settings_group(tr(cx, "settings.sources.title"), DesignIcon::Globe, cx)
            .id("service-sources")
            .child(
                v_flex()
                    .children(
                        [
                            (
                                "settings.sources.metadata",
                                "download-metadata-source",
                                &sources.metadata,
                            ),
                            (
                                "settings.sources.files",
                                "download-file-source",
                                &sources.files,
                            ),
                            (
                                "settings.sources.maven",
                                "maven-central-source",
                                &sources.maven_central,
                            ),
                            (
                                "settings.sources.content",
                                "download-content-source",
                                &sources.content_files,
                            ),
                        ]
                        .map(|(key, id, select)| {
                            source_select(tr(cx, key), id, select, disabled, cx)
                        }),
                    )
                    .child(
                        Label::new(tr(cx, "settings.sources.content-auto"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(self.render_doh(cx, disabled))
                    .child(self.render_fallen_proxy(cx, disabled))
                    .when_some(sources.error.clone(), |column, error| {
                        column.child(
                            Label::new(error)
                                .id("download-source-error")
                                .text_xs()
                                .text_color(cx.theme().danger),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_doh(&self, cx: &mut Context<'_, Self>, disabled: bool) -> impl IntoElement {
        let enabled = self.settings.as_ref().is_none_or(SettingsSnapshot::use_doh);
        let label = tr(cx, "settings.sources.doh.label");
        let switch = QuietSwitch::new("doh", label, enabled)
            .disabled(disabled)
            .on_change(cx.listener(|view, enabled, window, cx| {
                view.save_doh(*enabled, window, cx);
            }));
        switch_row(
            label,
            "doh-description",
            tr(cx, "settings.sources.doh.description"),
            switch,
            cx,
        )
    }

    fn render_fallen_proxy(&self, cx: &mut Context<'_, Self>, disabled: bool) -> impl IntoElement {
        let label = tr(cx, "settings.sources.fallen-proxy.label");
        let switch = QuietSwitch::new("fallen-proxy", label, self.fallen_proxy().is_some())
            .disabled(disabled)
            .on_change(cx.listener(|view, enabled, window, cx| {
                view.save_fallen_proxy(*enabled, window, cx);
            }));
        switch_row(
            label,
            "fallen-proxy-description",
            tr(cx, "settings.sources.fallen-proxy.description"),
            switch,
            cx,
        )
    }
}

fn switch_row(
    label: &'static str,
    id: &'static str,
    description: &'static str,
    switch: QuietSwitch,
    cx: &App,
) -> axlauncher_ui::Div {
    let copy = v_flex().gap_1().child(label).child(
        Label::new(description)
            .id(id)
            .text_xs()
            .text_color(cx.theme().muted_foreground),
    );
    library::preference_row(copy, switch.hide_label(), cx)
}
