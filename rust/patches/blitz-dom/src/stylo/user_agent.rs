//! User-agent stylesheets.

use std::sync::LazyLock;

use crate::DEFAULT_CSS;
use crate::url::DocumentUrl;
use style::media_queries::MediaList;
use style::servo_arc::Arc as ServoArc;
use style::stylesheets::{AllowImportRules, DocumentStyleSheet, Origin, Stylesheet};
use style::{context::QuirksMode, shared_lock::SharedRwLock};

use super::prefs::init_stylo_prefs;

/// A user-agent stylesheet, parsed with a read-only lock so that it can be shared between documents.
///
/// Documents with the same user-agent stylesheets (in the same order) also share Stylo's
/// cached user-agent cascade data. `@import` rules are ignored.
#[derive(Clone, Debug, PartialEq)]
pub struct UserAgentStylesheet(pub(crate) DocumentStyleSheet);

impl UserAgentStylesheet {
    pub fn parse(css: &str) -> Self {
        // Pref-gated UA declarations must be enabled before parsing.
        init_stylo_prefs();

        let lock = SharedRwLock::read_only();
        let data = Stylesheet::from_str(
            css,
            DocumentUrl::default().url_extra_data(),
            Origin::UserAgent,
            ServoArc::new(lock.wrap(MediaList::empty())),
            lock,
            None,
            None,
            QuirksMode::NoQuirks,
            AllowImportRules::No,
        );
        Self(DocumentStyleSheet(ServoArc::new(data)))
    }

    /// The default user-agent stylesheet ([`DEFAULT_CSS`]), parsed once.
    pub fn default_sheet() -> Self {
        static SHEET: LazyLock<UserAgentStylesheet> =
            LazyLock::new(|| UserAgentStylesheet::parse(DEFAULT_CSS));
        SHEET.clone()
    }

    /// htmlpdf patch: `box-sizing: content-box !important` on everything but tables (see
    /// [`crate::set_dompdf_box_sizing`]), parsed once. dompdf lays a table out border-box: its
    /// `width` is the outer width, borders and padding included. `body { margin: 0 }` (not
    /// `!important`, so an author rule wins): dompdf's stylesheet gives the body no margin, where
    /// the default sheet has 8px.
    pub fn content_box_sheet() -> Self {
        static SHEET: LazyLock<UserAgentStylesheet> = LazyLock::new(|| {
            UserAgentStylesheet::parse(
                "* { box-sizing: content-box !important }\n\
                 *::before, *::after { box-sizing: content-box !important }\n\
                 table { box-sizing: border-box !important }\n\
                 body { margin: 0 }",
            )
        });
        SHEET.clone()
    }

    pub fn sheet(&self) -> &DocumentStyleSheet {
        &self.0
    }
}
