//! A DirectWrite format and the settings it cannot carry.
use super::FontList;
use windows::Win32::Graphics::DirectWrite::*;
use windows_core::{Interface, Result};

/// What every paragraph of a field shares.
#[derive(Clone)]
pub(super) struct Format {
    pub text: IDWriteTextFormat,
    pub spacing: f32,
    pub tabular: bool,
    pub list: Option<FontList>,
}

impl Format {
    pub fn plain(text: IDWriteTextFormat) -> Self {
        Self {
            text,
            spacing: 0.,
            tabular: false,
            list: None,
        }
    }

    /// Set what a text format cannot carry.
    pub unsafe fn finish(
        &self,
        factory: &IDWriteFactory,
        layout: &IDWriteTextLayout,
        text: &[u16],
    ) -> Result<()> {
        let range = DWRITE_TEXT_RANGE {
            startPosition: 0,
            length: text.len() as u32,
        };
        if self.spacing != 0. {
            let layout: IDWriteTextLayout1 = layout.cast()?;
            layout.SetCharacterSpacing(0., self.spacing, 0., range)?;
        }
        if self.tabular {
            let figures = factory.CreateTypography()?;
            figures.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            layout.SetTypography(&figures, range)?;
        }
        if let Some(list) = &self.list {
            list.share(layout, text, 0)?;
        }
        Ok(())
    }
}
