use crate::{DateTimeOptions, PostcardBlobProvider, StyleLength};
use icu_calendar::{Calendar, Date};
use icu_datetime::fieldsets::enums::CompositeFieldSet;
use icu_datetime::input::{DateTime, Time, ZonedDateTime};
use icu_datetime::provider::fields::{FieldLength, FieldSymbol, Hour};
use icu_datetime::provider::pattern::{runtime::Pattern, PatternItem};
use icu_datetime::DateTimeFormatter;
use icu_decimal::provider::DecimalDigitsV1;
use icu_locale_core::Locale;
use icu_provider::buf::BufferMarker;
use icu_provider::prelude::*;
use std::cell::Cell;

/// The pattern is shared across time zones. Each formatter keeps its own zone.
pub struct DateTimePattern {
    pub locale: String,
    pub calendar: &'static str,
    pub numbering_system: String,
    pub hour_cycle: Option<&'static str>,
    pub era: Option<&'static str>,
    pub year: Option<&'static str>,
    pub month: Option<&'static str>,
    pub day: Option<&'static str>,
    pub date_style: Option<StyleLength>,
    pub time_style: Option<StyleLength>,
}

pub(crate) struct CachedDateTimeFmt {
    pub(crate) formatter: DateTimeFormatter<CompositeFieldSet>,
    pub(crate) pattern: DateTimePattern,
}

// ICU4X exposes the resolved numbering system on the successful digits request,
// after any fallback from an unsupported Unicode nu extension.
struct DateTimeData<'a> {
    provider: &'a PostcardBlobProvider,
    numbering_system: Cell<Option<String>>,
}

impl DynamicDataProvider<BufferMarker> for DateTimeData<'_> {
    fn load_data(
        &self,
        marker: DataMarkerInfo,
        req: DataRequest,
    ) -> Result<DataResponse<BufferMarker>, DataError> {
        let data = self.provider.load_data(marker, req)?;
        if marker.id == DecimalDigitsV1::INFO.id {
            self.numbering_system
                .set(Some(req.id.marker_attributes.as_str().to_owned()));
        }
        Ok(data)
    }
}

impl CachedDateTimeFmt {
    pub(crate) fn new(
        provider: &PostcardBlobProvider,
        locale: Locale,
        options: &DateTimeOptions,
        fields: CompositeFieldSet,
    ) -> Result<Self, String> {
        let data = DateTimeData {
            provider,
            numbering_system: Cell::default(),
        };
        let formatter =
            DateTimeFormatter::try_new_with_buffer_provider(&data, (&locale).into(), fields)
                .map_err(|e| format!("DateTimeFormatter({locale}): {e}"))?;
        let numbering_system = data
            .numbering_system
            .take()
            .ok_or("DateTimeFormatter did not load digits")?;
        let calendar = formatter
            .calendar()
            .calendar_algorithm()
            .ok_or("DateTimeFormatter has no calendar identifier")?
            .as_str();
        let mut resolved = DateTimePattern {
            locale: resolved_locale(locale, calendar, &numbering_system),
            calendar,
            numbering_system,
            hour_cycle: None,
            era: None,
            year: None,
            month: None,
            day: None,
            date_style: options.date_style,
            time_style: options.time_style,
        };
        if options.date_style.is_none() || options.time_style.is_some() {
            resolved.read_fields(&formatter);
        }
        Ok(Self {
            formatter,
            pattern: resolved,
        })
    }
}

impl DateTimePattern {
    fn read_fields(&mut self, formatter: &DateTimeFormatter<CompositeFieldSet>) {
        // ICU4X selects a pattern for a date. Use a fixed modern year so a
        // historical era or the host clock cannot affect the reported fields.
        let date = Date::try_new_iso(2000, 1, 1).expect("valid reference date");
        let time = Time::start_of_day();
        let sample = ZonedDateTime {
            date: date.to_any(),
            time,
            zone: icu_time::TimeZoneInfo::utc().at_date_time(DateTime { date, time }),
        };
        let pattern: Pattern = formatter.format(&sample).pattern().into();
        for item in pattern.items.iter() {
            let PatternItem::Field(field) = item else {
                continue;
            };
            if let FieldSymbol::Hour(hour) = field.symbol {
                self.hour_cycle = Some(match hour {
                    Hour::H11 => "h11",
                    Hour::H12 => "h12",
                    Hour::H23 => "h23",
                });
            }
            if self.date_style.is_some() || self.time_style.is_some() {
                continue;
            }
            let width = if field.length == FieldLength::Two {
                "2-digit"
            } else {
                "numeric"
            };
            match field.symbol {
                FieldSymbol::Era => {
                    self.era = Some(match field.length {
                        FieldLength::Four => "long",
                        FieldLength::Five => "narrow",
                        _ => "short",
                    })
                }
                FieldSymbol::Year(_) => self.year = Some(width),
                FieldSymbol::Month(_) => self.month = Some(width),
                FieldSymbol::Day(_) => self.day = Some(width),
                _ => {}
            }
        }
    }
}

fn resolved_locale(mut locale: Locale, calendar: &str, numbering_system: &str) -> String {
    let unicode = &mut locale.extensions.unicode;
    unicode.attributes.clear();
    for (key, value) in unicode.keywords.clear().iter() {
        let supported = match key.as_str() {
            "ca" => *value == calendar,
            "nu" => *value == numbering_system,
            "hc" => ["h11", "h12", "h23"].iter().any(|cycle| value == cycle),
            _ => false,
        };
        if supported {
            unicode.keywords.set(*key, value.clone());
        }
    }
    locale.to_string()
}
