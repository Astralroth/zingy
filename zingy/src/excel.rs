use crate::{WebError, language::say};
use axum::{
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use rust_xlsxwriter::{ExcelDateTime, Format, FormatAlign, Workbook, Worksheet, XlsxError};
use std::{collections::HashMap, fmt};

/// How many rows a file can have, unless [`Excel::max_rows`] says otherwise.
const MAX_ROWS: usize = 20_000;

/// The ones that Excel can open, without the titles.
const EXCEL_ROWS: usize = 1_048_575;

/// What fits in a cell and in the name of a sheet. Excel counts as UTF-16 does.
const TEXT_LENGTH: usize = 32_767;
const SHEET_LENGTH: usize = 31;

/// In bytes. Most systems accept up to 255, and the browser can add something, such as ` (1)`.
const FILE_LENGTH: usize = 200;

/// Excel only keeps the first 15 digits of a number.
const FIRST_LOST: u64 = 1_000_000_000_000_000;

/// From this many, Excel shows a number as `1.23E+11` if it has no format.
const FIRST_SHORTENED: u64 = 100_000_000_000;

/// The highest number that Excel accepts, more or less.
const HIGHEST: f64 = 9.99e307;

/// How many decimals a format can have.
const MAX_DECIMALS: u8 = 30;

const KIND: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// An Excel file with a table, for people to download. The titles stay in sight and have
/// filters.
///
/// ```
/// use zingy::{Cell, Excel, WebError};
/// use axum::response::Response;
///
/// struct Order { id: i64, customer: String, notes: String, cents: i64, sent: Option<String> }
///
/// async fn export() -> Result<Response, WebError> {
///     let orders = vec![Order {
///         id: 7,
///         customer: "Ana".into(),
///         notes: "Leave it at the door".into(),
///         cents: 1_234_50,
///         sent: Some("2026-12-22".into()),
///     }];
///     Excel::new("orders")
///         .sheet("Orders")
///         .column("Number", 9)
///         .column("Customer", 25)
///         .column("Notes", 60)
///         .column("Total (USD)", 14)
///         .column("Sent", 12)
///         .rows(orders.into_iter().map(|order| [
///             Cell::integer(order.id),
///             Cell::text(order.customer),
///             Cell::long_text(order.notes),
///             Cell::money(order.cents, 2),
///             order.sent.map(Cell::date).unwrap_or_default(),
///         ]))
///         .download()
///         .await
/// }
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// # assert_eq!(export().await.unwrap().status(), 200);
/// # }
/// ```
///
/// Go to its address with a plain link, `a href="/orders/export"`: htmx can't download files.
///
/// All of it is in memory until it is sent, so there is a limit of rows: see
/// [`Self::max_rows`].
#[derive(Clone)]
#[must_use = "it is only made by `download` or `bytes`"]
pub struct Excel {
    name: String,
    sheet: String,
    columns: Vec<(String, u8)>,
    rows: Vec<Vec<Cell>>,
    max_rows: usize,
    /// Some row was left out.
    too_many: bool,
    too_many_text: String,
    texts: [String; 2],
}

/// Without its content, which can be personal.
impl fmt::Debug for Excel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Excel")
            .field("name", &self.name)
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl Excel {
    /// `name` is the one of the file, with or without `.xlsx`. It can have any letters: what a
    /// file can't have in its name, such as `/`, becomes `_`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sheet: String::new(),
            columns: Vec::new(),
            rows: Vec::new(),
            max_rows: MAX_ROWS,
            too_many: false,
            too_many_text: say(
                "There are too many rows for one file. Go back and filter them first.",
                "Hay demasiadas filas para un archivo. Vuelve atrás y fíltralas primero.",
            )
            .into(),
            texts: [say("Yes", "Sí").into(), say("No", "No").into()],
        }
    }
    /// The name of the sheet, instead of `Sheet1`, or `Hoja1` in Spanish. Only its first 31 characters are kept, without
    /// the ones that Excel doesn't accept there: `[ ] : * ? / \`.
    pub fn sheet(mut self, name: impl Into<String>) -> Self {
        self.sheet = name.into();
        self
    }
    /// Adds one on the right. `width` is how many digits fit in it, more or less.
    pub fn column(mut self, title: impl Into<String>, width: u8) -> Self {
        self.columns.push((title.into(), width));
        self
    }
    /// Adds one below, with a cell for each column. If there are fewer, the last ones are empty.
    /// If there are more, the file isn't made.
    pub fn row(mut self, cells: impl IntoIterator<Item = Cell>) -> Self {
        self.add(cells);
        self
    }
    /// Adds several, as [`Self::row`] does.
    pub fn rows<R: IntoIterator<Item = Cell>>(mut self, rows: impl IntoIterator<Item = R>) -> Self {
        for row in rows {
            self.add(row);
            if self.too_many {
                break;
            }
        }
        self
    }
    /// So that one file doesn't use up the memory, it can have up to 20,000 rows, which take
    /// about 80 MB while it is made if they have ten columns. Say how many before you add them.
    /// Excel can't open more than 1,048,575.
    ///
    /// With more, the file isn't made: nobody would notice that some are missing. Ask the
    /// database for one more than this, so that it doesn't bring them all either.
    pub fn max_rows(mut self, rows: usize) -> Self {
        self.max_rows = rows.min(EXCEL_ROWS);
        self
    }
    /// What whoever asked for it reads if there are too many rows.
    pub fn too_many_text(mut self, text: impl Into<String>) -> Self {
        self.too_many_text = text.into();
        self
    }
    /// What the cells of [`Cell::yes_no`] say.
    pub fn yes_no_texts(mut self, yes: impl Into<String>, no: impl Into<String>) -> Self {
        self.texts = [yes.into(), no.into()];
        self
    }

    /// Makes the file and answers with it, for the browser to save it. With too many rows, it
    /// answers with the status 422 and a text that says so.
    ///
    /// It is made in another thread: meanwhile, the server keeps answering.
    pub async fn download(self) -> Result<Response, WebError> {
        if self.is_too_long() {
            let status = StatusCode::UNPROCESSABLE_ENTITY;
            return Ok((status, self.too_many_text).into_response());
        }
        let headers = [
            (header::CONTENT_TYPE, KIND.to_owned()),
            (header::CONTENT_DISPOSITION, disposition(&self.name)),
        ];
        Ok((headers, self.bytes().await?).into_response())
    }

    /// The content of the file, to save it or to send it some other way. With too many rows, it
    /// is an error.
    pub async fn bytes(self) -> Result<Vec<u8>, WebError> {
        if self.is_too_long() {
            return Err(failed(format!("it has more than {} rows", self.max_rows)));
        }
        if self.columns.is_empty() {
            return Err(failed("it has no columns"));
        }
        let columns = self.columns.len();
        if let Some(at) = self.rows.iter().position(|row| row.len() > columns) {
            let cells = self.rows[at].len();
            return Err(failed(format!(
                "row {} has {cells} cells, for {columns} columns",
                at + 1
            )));
        }
        let made = tokio::task::spawn_blocking(move || self.workbook()).await;
        made.map_err(failed)?.map_err(failed)
    }

    fn add(&mut self, cells: impl IntoIterator<Item = Cell>) {
        if self.rows.len() < self.max_rows {
            self.rows.push(cells.into_iter().collect());
        } else {
            self.too_many = true;
        }
    }

    fn is_too_long(&self) -> bool {
        self.too_many || self.rows.len() > self.max_rows
    }

    fn workbook(self) -> Result<Vec<u8>, XlsxError> {
        let mut book = Workbook::new();
        let sheet = book.add_worksheet();
        sheet.set_name(sheet_name(&self.sheet))?;
        sheet.set_freeze_panes(1, 0)?;
        let bold = Format::new().set_bold();
        // It has one, or it wouldn't get here.
        let last = self.columns.len().saturating_sub(1);
        let last = u16::try_from(last).map_err(|_| XlsxError::RowColumnLimitError)?;
        sheet.autofilter(0, 0, self.rows.len() as u32, last)?;
        for (at, (title, width)) in (0..).zip(self.columns) {
            // With 0, Excel would hide it.
            sheet.set_column_width(at, width.max(1))?;
            sheet.write_string_with_format(0, at, clean(title), &bold)?;
        }
        let mut formats = Formats::new(self.texts);
        for (row, cells) in (1..).zip(self.rows) {
            for (column, cell) in (0..).zip(cells) {
                formats.write(sheet, row, column, cell)?;
            }
        }
        book.save_to_buffer()
    }
}

/// What goes in a cell of an [`Excel`] file. The default is an empty one, for what may not be
/// there: `due.map(Cell::date).unwrap_or_default()`.
#[derive(Clone, Debug, Default)]
pub struct Cell(Content);

#[derive(Clone, Debug, Default)]
enum Content {
    #[default]
    Empty,
    Text(String),
    LongText(String),
    Integer(i64),
    Decimal(f64, u8),
    Money(i64, u8),
    Percent(f64, u8),
    Date(String),
    DateTime(String),
    YesNo(bool),
}

impl Cell {
    pub fn empty() -> Self {
        Self::default()
    }
    /// It is always a text, never a formula, even if it starts with `=`. That is also how to
    /// keep the zeros of a code such as `007`.
    ///
    /// Only 32,767 characters fit in a cell. If there are more, it ends with `…`.
    pub fn text(text: impl Into<String>) -> Self {
        Self(Content::Text(text.into()))
    }
    /// Like [`Self::text`], in as many lines as it needs. The others go on over the next cells.
    pub fn long_text(text: impl Into<String>) -> Self {
        Self(Content::LongText(text.into()))
    }
    /// With more than 15 digits it is written as a text: as a number, Excel would change the last
    /// ones.
    pub fn integer(number: impl Into<i64>) -> Self {
        Self(Content::Integer(number.into()))
    }
    /// Shown with that many decimals. The cell keeps all of them. It is empty if it isn't a
    /// number, such as the result of dividing by zero.
    pub fn decimal(number: impl Into<f64>, decimals: u8) -> Self {
        Self(Content::Decimal(number.into(), decimals))
    }
    /// In the smallest unit, as in [`MoneyField`](crate::components::MoneyField): 123450 is
    /// `1,234.50` with two decimals. It doesn't say the currency: write it in the title.
    pub fn money(units: impl Into<i64>, decimals: u8) -> Self {
        Self(Content::Money(units.into(), decimals))
    }
    /// From 0 to 100: 12.5 is `12.5%` with one decimal.
    pub fn percent(number: impl Into<f64>, decimals: u8) -> Self {
        Self(Content::Percent(number.into(), decimals))
    }
    /// A `NaiveDate` of chrono, or a text such as `2026-12-22`. With anything else, and before
    /// 1900, which Excel doesn't have, the cell has it as a text.
    pub fn date(day: impl fmt::Display) -> Self {
        Self(Content::Date(day.to_string()))
    }
    /// A `NaiveDateTime` or a `DateTime` of chrono, or a text such as `2026-12-22T15:04:05Z`.
    ///
    /// Excel has no time zones, so it shows the time as it comes: give it in the one of
    /// whoever reads it. With anything that isn't a date, it does as [`Self::date`].
    pub fn date_time(moment: impl fmt::Display) -> Self {
        Self(Content::DateTime(moment.to_string()))
    }
    /// `Yes` or `No`, unless [`Excel::yes_no_texts`] says otherwise.
    pub fn yes_no(yes: bool) -> Self {
        Self(Content::YesNo(yes))
    }
}

/// How each kind of cell looks.
struct Formats {
    top: Format,
    wrapped: Format,
    /// By how Excel writes them.
    numbers: HashMap<String, Format>,
    texts: [String; 2],
}

impl Formats {
    fn new(texts: [String; 2]) -> Self {
        let top = Format::new().set_align(FormatAlign::Top);
        Self {
            wrapped: top.clone().set_text_wrap(),
            top,
            numbers: HashMap::new(),
            texts,
        }
    }

    fn write(
        &mut self,
        sheet: &mut Worksheet,
        row: u32,
        column: u16,
        Cell(content): Cell,
    ) -> Result<(), XlsxError> {
        let decimals = |start: &str, decimals: u8| match decimals.min(MAX_DECIMALS) {
            0 => start.to_owned(),
            some => format!("{start}.{}", "0".repeat(some.into())),
        };
        let (number, format) = match content {
            Content::Empty => return Ok(()),
            Content::Text(text) => return self.text(sheet, row, column, text, false),
            Content::LongText(text) => return self.text(sheet, row, column, text, true),
            Content::YesNo(yes) => {
                let text = self.texts[usize::from(!yes)].clone();
                return self.text(sheet, row, column, text, false);
            }
            Content::Integer(number) if number.unsigned_abs() >= FIRST_LOST => {
                return self.text(sheet, row, column, number.to_string(), false);
            }
            Content::Integer(number) if number.unsigned_abs() >= FIRST_SHORTENED => {
                (number as f64, "0".into())
            }
            Content::Integer(number) => {
                sheet.write_number_with_format(row, column, number as f64, &self.top)?;
                return Ok(());
            }
            Content::Money(units, places) if units.unsigned_abs() >= FIRST_LOST => {
                return self.text(sheet, row, column, plain(units, places), false);
            }
            Content::Money(units, places) => (
                units as f64 / 10_f64.powi(places.into()),
                decimals("#,##0", places),
            ),
            Content::Decimal(number, places) => (number, decimals("0", places)),
            Content::Percent(number, places) => (number / 100.0, decimals("0", places) + "%"),
            Content::Date(text) => match moment(&text, false) {
                Some(day) => (day, "yyyy-mm-dd".into()),
                None => return self.text(sheet, row, column, text, false),
            },
            Content::DateTime(text) => match moment(&text, true) {
                Some(moment) => (moment, "yyyy-mm-dd hh:mm".into()),
                None => return self.text(sheet, row, column, text, false),
            },
        };
        // This also leaves out what isn't a number.
        if number.abs() <= HIGHEST {
            // Excel doesn't have the ones that are so close to zero.
            let number = if number.is_normal() { number } else { 0.0 };
            let top = &self.top;
            let format = self
                .numbers
                .entry(format)
                .or_insert_with_key(|format| top.clone().set_num_format(format));
            sheet.write_number_with_format(row, column, number, format)?;
        }
        Ok(())
    }

    fn text(
        &self,
        sheet: &mut Worksheet,
        row: u32,
        column: u16,
        text: String,
        wrap: bool,
    ) -> Result<(), XlsxError> {
        let text = clean(text);
        let format = if wrap { &self.wrapped } else { &self.top };
        // It is a text without this too, but Excel would take it for a formula as soon as
        // someone edits the cell.
        if text.starts_with(['=', '+', '-', '@']) {
            let format = format.clone().set_quote_prefix();
            sheet.write_string_with_format(row, column, text, &format)?;
        } else {
            sheet.write_string_with_format(row, column, text, format)?;
        }
        Ok(())
    }
}

/// Without what Excel doesn't accept, and with its line breaks.
fn clean(mut text: String) -> String {
    let wrong = |c: char| {
        (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{fffe}'..='\u{ffff}')
    };
    if text.contains(wrong) {
        text = text.replace("\r\n", "\n").replace('\r', "\n");
        text.retain(|c| !wrong(c));
    }
    if cut(&text, TEXT_LENGTH).len() < text.len() {
        text.truncate(cut(&text, TEXT_LENGTH - 1).len());
        text.push('…');
    }
    text
}

/// The start of a text, as Excel counts.
fn cut(text: &str, length: usize) -> &str {
    // Each byte is at most one of the ones that Excel counts.
    if text.len() <= length {
        return text;
    }
    let mut used = 0;
    let end = text.char_indices().find(|(_, c)| {
        used += c.len_utf16();
        used > length
    });
    end.map_or(text, |(end, _)| &text[..end])
}

/// One that Excel accepts.
fn sheet_name(name: &str) -> String {
    let wrong = |c: char| c.is_control() || "[]:*?/\\\u{fffe}\u{ffff}".contains(c);
    let name = name.replace(wrong, " ");
    let outside = |c: char| c.is_whitespace() || c == '\'';
    let name = cut(name.trim_matches(outside), SHEET_LENGTH).trim_end_matches(outside);
    match name {
        "" => say("Sheet1", "Hoja1").into(),
        // Excel keeps this one for itself.
        _ if name.eq_ignore_ascii_case("history") => format!("{name}_"),
        _ => name.into(),
    }
}

/// The header that makes the browser save the file with that name.
fn disposition(name: &str) -> String {
    // The last ones write from right to left: they can hide what kind of file it is.
    let wrong = |c: char| {
        c.is_control()
            || "/\\:*?\"<>|".contains(c)
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let name = name.replace(wrong, "_");
    let name = match name.rsplit_once('.') {
        Some((name, end)) if end.eq_ignore_ascii_case("xlsx") => name,
        _ => &name,
    };
    let outside = |c: char| c.is_whitespace() || c == '.';
    let name = name.trim_matches(outside);
    let name = &name[..name.floor_char_boundary(FILE_LENGTH)];
    let name = match name.trim_end_matches(outside) {
        "" => "data",
        name => name,
    };
    let simple = |c: char| c.is_ascii() && c != '%';
    let plain = name.replace(|c| !simple(c), "_");
    let mut header = format!("attachment; filename=\"{plain}.xlsx\"");
    if plain != name {
        header.push_str("; filename*=UTF-8''");
        for byte in name.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                header.push(byte.into());
            } else {
                header.push_str(&format!("%{byte:02X}"));
            }
        }
        header.push_str(".xlsx");
    }
    header
}

/// The number that Excel gives to `2026-12-22` or `2026-12-22T15:04:05Z`, also as chrono writes
/// them: with a space, a fraction or another time zone.
fn moment(text: &str, with_time: bool) -> Option<f64> {
    let number = |text: &str, length: usize| {
        let valid = text.len() == length && text.bytes().all(|b| b.is_ascii_digit());
        valid.then(|| text.parse::<u16>().ok()).flatten()
    };
    let text = text.trim();
    let (day, time) = match text.split_once(['T', ' ']) {
        Some((day, time)) => (day, Some(time)),
        None => (text, None),
    };
    let [year, month, day]: [&str; 3] = day.split('-').collect::<Vec<_>>().try_into().ok()?;
    let (year, month, day) = (number(year, 4)?, number(month, 2)?, number(day, 2)?);
    // Excel believes that 1900 had a February 29, and has a day 0 before that year.
    if year < 1900 || (year, month, day) == (1900, 2, 29) {
        return None;
    }
    let day = ExcelDateTime::from_ymd(year, month as u8, day as u8).ok()?;
    let Some(time) = time else {
        return Some(day.to_excel());
    };

    let end = time.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.');
    let (time, zone) = time.split_at(end.unwrap_or(time.len()));
    let zone = zone.trim();
    let offset = zone.strip_prefix(['+', '-']).is_some_and(|offset| {
        let offset = offset.split_once(':').unwrap_or((offset, "00"));
        number(offset.0, 2).is_some() && number(offset.1, 2).is_some()
    });
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let mut parts = time.split(':');
    let (hour, minute) = (number(parts.next()?, 2)?, number(parts.next()?, 2)?);
    let second = parts.next().map_or(Some(0), |second| number(second, 2))?;
    let valid = hour < 24
        && minute < 60
        && second < 60
        && parts.next().is_none()
        && fraction.bytes().all(|b| b.is_ascii_digit())
        && (offset || matches!(zone, "" | "Z" | "UTC"));
    if !valid {
        return None;
    }
    if !with_time {
        return Some(day.to_excel());
    }
    let moment = day.and_hms(hour, minute as u8, second).ok()?;
    Some(moment.to_excel())
}

/// An amount as a text, for the ones that Excel would round.
fn plain(units: i64, decimals: u8) -> String {
    let decimals = usize::from(decimals);
    let sign = if units < 0 { "-" } else { "" };
    let digits = format!("{:0>1$}", units.unsigned_abs(), decimals + 1);
    let (whole, fraction) = digits.split_at(digits.len() - decimals);
    let point = if decimals > 0 { "." } else { "" };
    format!("{sign}{whole}{point}{fraction}")
}

fn failed(error: impl fmt::Display) -> WebError {
    WebError::Internal(format!("can't make the Excel file: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// The files that are inside the Excel file.
    struct Parts(zip::ZipArchive<std::io::Cursor<Vec<u8>>>);

    impl Parts {
        async fn of(file: Excel) -> Self {
            let bytes = file.bytes().await.unwrap();
            Self(zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap())
        }
        fn read(&mut self, name: &str) -> String {
            let mut text = String::new();
            let mut part = self.0.by_name(name).unwrap();
            part.read_to_string(&mut text).unwrap();
            text
        }
        fn sheet(&mut self) -> String {
            self.read("xl/worksheets/sheet1.xml")
        }
        /// The kind of a cell, such as `n` or `s`, its value and how it is shown.
        fn cell(&mut self, name: &str) -> Option<(String, String, String)> {
            let sheet = self.sheet();
            let (_, cell) = sheet.split_once(&format!("<c r=\"{name}\""))?;
            let (attributes, rest) = cell.split_once('>')?;
            let attribute = |all: &str, name: &str| {
                let (_, value) = all.split_once(&format!("{name}=\""))?;
                Some(value.split_once('"')?.0.to_owned())
            };
            let kind = attribute(attributes, " t").unwrap_or("n".into());
            let value = rest.strip_prefix("<v>").and_then(|v| v.split_once("</v>"));
            let mut value = value.map_or(String::new(), |(value, _)| value.into());
            if kind == "s" {
                let texts = self.read("xl/sharedStrings.xml");
                let text = texts.split("<si>").nth(value.parse::<usize>().unwrap() + 1);
                let (_, text) = text.unwrap().split_once('>').unwrap();
                value = text.split_once("</t>").unwrap().0.into();
            }
            let styles = self.read("xl/styles.xml");
            let (_, looks) = styles.split_once("<cellXfs").unwrap();
            let look: usize = attribute(attributes, " s").map_or(0, |s| s.parse().unwrap());
            let look = looks.split("<xf ").nth(look + 1).unwrap();
            let id = attribute(look, "numFmtId").unwrap();
            let shown = styles.split_once(&format!("<numFmt numFmtId=\"{id}\" "));
            let shown = shown.and_then(|(_, format)| attribute(format, "formatCode"));
            Some((kind, value, shown.unwrap_or("General".into())))
        }
        /// Like [`Self::cell`], without how it is shown.
        fn value(&mut self, name: &str) -> (String, String) {
            let (kind, value, _) = self.cell(name).expect("the cell is empty");
            (kind, value)
        }
    }

    fn one_column() -> Excel {
        Excel::new("x").column("X", 10)
    }

    fn text(value: &str) -> (String, String) {
        ("s".into(), value.into())
    }

    fn of_kind(value: &str, shown: &str) -> Option<(String, String, String)> {
        Some(("n".into(), value.into(), shown.into()))
    }

    #[tokio::test]
    async fn writes_each_kind_of_cell() {
        let cells = [
            Cell::text("Ñandú <b> & 😀"),
            Cell::long_text("one\ntwo"),
            Cell::integer(7),
            Cell::decimal(2.345, 2),
            Cell::money(-123_450, 2),
            Cell::money(500, 0),
            Cell::percent(12.5, 1),
            Cell::date("2026-12-22"),
            Cell::date_time("2026-12-22T12:00:00Z"),
            Cell::yes_no(true),
            Cell::yes_no(false),
            Cell::empty(),
        ];
        let mut file = Excel::new("x").sheet("A & B").yes_no_texts("Sí", "No");
        for at in 0..cells.len() {
            file = file.column(format!("C{at}"), 12);
        }
        let mut file = Parts::of(file.row(cells)).await;
        assert_eq!(file.value("A1"), text("C0"));
        assert_eq!(file.value("A2"), text("Ñandú &lt;b&gt; &amp; 😀"));
        assert_eq!(file.value("B2"), text("one\ntwo"));
        assert_eq!(file.cell("C2"), of_kind("7", "General"));
        assert_eq!(file.cell("D2"), of_kind("2.345", "0.00"));
        assert_eq!(file.cell("E2"), of_kind("-1234.5", "#,##0.00"));
        assert_eq!(file.cell("F2"), of_kind("500", "#,##0"));
        assert_eq!(file.cell("G2"), of_kind("0.125", "0.0%"));
        assert_eq!(file.cell("H2"), of_kind("46378", "yyyy-mm-dd"));
        assert_eq!(file.cell("I2"), of_kind("46378.5", "yyyy-mm-dd hh:mm"));
        assert_eq!(file.value("J2"), text("Sí"));
        assert_eq!(file.value("K2"), text("No"));
        assert_eq!(file.cell("L2"), None);

        let sheet = file.sheet();
        assert!(sheet.contains("<autoFilter ref=\"A1:L2\"/>"), "{sheet}");
        assert!(sheet.contains("state=\"frozen\"") && sheet.contains("ySplit=\"1\""));
        assert!(file.read("xl/workbook.xml").contains("name=\"A &amp; B\""));
        let styles = file.read("xl/styles.xml");
        assert!(styles.contains("wrapText=\"1\"") && styles.contains("<b/>"));
    }

    #[tokio::test]
    async fn a_text_is_never_a_formula() {
        let typed = ["=1+1", "+1", "-1", "@A1", "\u{1}=1", "{=1}", "007"];
        let file = one_column().column("=2+2", 10);
        let mut file =
            Parts::of(file.rows(typed.map(|t| [Cell::text(t), Cell::long_text(t)]))).await;
        assert_eq!(file.value("B1"), text("=2+2"));
        for (row, typed) in (2..).zip(typed) {
            let typed = text(typed.trim_start_matches('\u{1}'));
            assert_eq!(file.value(&format!("A{row}")), typed);
            assert_eq!(file.value(&format!("B{row}")), typed);
        }
        assert!(!file.sheet().contains("<f>"));
        // Not even when someone edits it. Once for each way to show a text.
        let styles = file.read("xl/styles.xml");
        assert_eq!(styles.matches("quotePrefix=\"1\"").count(), 2);
    }

    #[test]
    fn a_text_has_what_excel_accepts() {
        let clean = |text: &str| clean(text.into());
        assert_eq!(clean("a\tb\nc\r\nd\re"), "a\tb\nc\nd\ne");
        assert_eq!(clean("\0a\u{b}\u{1b}[0m\u{ffff}\u{fffe}\u{85}"), "a[0m");
        let fits = "a".repeat(TEXT_LENGTH);
        assert_eq!(clean(&fits), fits);
        let long = clean(&(fits + "b"));
        assert_eq!(long.encode_utf16().count(), TEXT_LENGTH);
        assert!(long.ends_with("a…"));
        // It counts twice, and can't be split.
        let long = clean(&"😀".repeat(TEXT_LENGTH));
        assert_eq!(long.encode_utf16().count(), TEXT_LENGTH);
        assert!(long.ends_with("😀…"));
        let fits = "ñ".repeat(TEXT_LENGTH);
        assert_eq!(clean(&fits), fits);
    }

    #[tokio::test]
    async fn no_digit_is_lost() {
        let numbers = [
            99_999_999_999,
            100_000_000_000,
            -999_999_999_999_999,
            1_000_000_000_000_000,
            i64::MAX,
            i64::MIN,
        ];
        let file = one_column().column("M", 10);
        let mut file =
            Parts::of(file.rows(numbers.map(|n| [Cell::integer(n), Cell::money(n, 2)]))).await;
        assert_eq!(file.cell("A2"), of_kind("99999999999", "General"));
        assert_eq!(file.cell("A3"), of_kind("100000000000", "0"));
        assert_eq!(file.cell("A4"), of_kind("-999999999999999", "0"));
        assert_eq!(file.value("A5"), text("1000000000000000"));
        assert_eq!(file.value("A6"), text("9223372036854775807"));
        assert_eq!(file.value("A7"), text("-9223372036854775808"));
        assert_eq!(file.cell("B4"), of_kind("-9999999999999.99", "#,##0.00"));
        assert_eq!(file.value("B7"), text("-92233720368547758.08"));
        assert_eq!(plain(-5, 2), "-0.05");
        assert_eq!(plain(5, 0), "5");
        assert_eq!(plain(i64::MAX, 255).len(), 257);
    }

    #[tokio::test]
    async fn what_is_not_a_number_is_empty() {
        let numbers = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MAX,
            0.1,
            -0.5,
            5e-324,
        ];
        let rows = numbers.map(|n| [Cell::decimal(n, 255), Cell::percent(n, 0)]);
        let rows = rows
            .into_iter()
            .chain([[Cell::money(1, 255), Cell::empty()]]);
        let mut file = Parts::of(one_column().column("P", 10).rows(rows)).await;
        for row in 2..5 {
            assert_eq!(file.cell(&format!("A{row}")), None);
            assert_eq!(file.cell(&format!("B{row}")), None);
        }
        assert_eq!(file.cell("A5"), None);
        let thirty = format!("0.{}", "0".repeat(30));
        assert_eq!(file.cell("A6"), of_kind("0.1", &thirty));
        assert_eq!(file.cell("B7"), of_kind("-0.005", "0%"));
        assert_eq!(file.cell("A8"), of_kind("0", &thirty));
        assert!(file.cell("A9").is_some());
    }

    #[test]
    fn reads_dates_as_they_are_written() {
        let day = |text| moment(text, false);
        let time = |text| moment(text, true);
        assert_eq!(day("1900-01-01"), Some(1.0));
        assert_eq!(day("1900-02-28"), Some(59.0));
        assert_eq!(day("1900-03-01"), Some(61.0));
        assert_eq!(day("2024-02-29"), Some(45_351.0));
        assert_eq!(day("9999-12-31"), Some(2_958_465.0));
        assert_eq!(day("2026-12-22T23:59:59Z"), Some(46_378.0));
        assert_eq!(time("2026-12-22"), Some(46_378.0));
        // As the texts of the library, and as chrono writes its types.
        for noon in [
            "2026-12-22T12:00Z",
            "2026-12-22T12:00:00",
            "2026-12-22 12:00:00",
            "2026-12-22 12:00:00.123456789",
            "2026-12-22 12:00:00 UTC",
            "2026-12-22 12:00:00 -03:00",
            "2026-12-22T12:00:00.5+05:30",
        ] {
            assert_eq!(time(noon), Some(46_378.5), "{noon}");
        }
        for wrong in [
            "",
            "tomorrow",
            "1899-12-31",
            "1900-02-29",
            "2026-02-29",
            "2026-13-01",
            "2026-1-1",
            "+2026-01-01",
            "+10000-01-01",
            "22/12/2026",
            "2026-12-22T",
            "2026-12-22T24:00",
            "2026-12-22T12:60",
            "2026-12-22T12:00:60",
            "2026-12-22T12:00:00:00",
            "2026-12-22 03:00 PM",
            "2026-12-22T12:00:00.1.2",
            "2026-12-22T12:00+ñ",
            "２026-12-22",
        ] {
            assert_eq!((day(wrong), time(wrong)), (None, None), "{wrong}");
        }
    }

    #[tokio::test]
    async fn what_is_not_a_date_is_a_text() {
        let rows = ["1492-10-12", "=1"].map(|t| [Cell::date(t), Cell::date_time(t)]);
        let mut file = Parts::of(one_column().column("T", 10).rows(rows)).await;
        assert_eq!(file.value("A2"), text("1492-10-12"));
        assert_eq!(file.value("B2"), text("1492-10-12"));
        assert_eq!(file.value("A3"), text("=1"));
    }

    #[tokio::test]
    async fn speaks_spanish() {
        let _spanish = crate::language::tests::in_spanish();
        assert_eq!(sheet_name(""), "Hoja1");
        let answers = || {
            let file = Excel::new("a").column("A", 9);
            file.rows([true, false].map(|yes| [Cell::yes_no(yes)]))
        };
        let mut file = Parts::of(answers()).await;
        let text = |text: &str| ("s".to_owned(), text.to_owned());
        assert_eq!(file.value("A2"), text("Sí"));
        assert_eq!(file.value("A3"), text("No"));
        let long = Excel::new("a").max_rows(0).column("A", 9);
        let long = long.row([Cell::yes_no(true)]).download().await.unwrap();
        let body = axum::body::to_bytes(long.into_body(), 1000).await.unwrap();
        assert!(body.starts_with("Hay demasiadas filas".as_bytes()));
    }

    #[tokio::test]
    async fn the_sheet_has_a_name_that_excel_accepts() {
        for (name, expected) in [
            ("", "Sheet1"),
            ("'", "Sheet1"),
            ("[]:*?/\\", "Sheet1"),
            ("2026/12: a [b]", "2026 12  a  b"),
            ("'Ana's'", "Ana's"),
            ("history", "history_"),
            ("Año 😀", "Año 😀"),
        ] {
            assert_eq!(sheet_name(name), expected);
        }
        assert_eq!(sheet_name(&"a".repeat(40)), "a".repeat(31));
        assert_eq!(sheet_name(&"😀".repeat(40)), "😀".repeat(15));
        // The apostrophe would be the last one.
        assert_eq!(sheet_name(&("a".repeat(30) + "'b")), "a".repeat(30));
        for name in ["\0\u{ffff}", "' x '", "a'b"] {
            Parts::of(one_column().sheet(name)).await;
        }
    }

    #[test]
    fn the_name_of_the_file_cannot_change_the_header() {
        let simple = |name: &str| format!("attachment; filename=\"{name}.xlsx\"");
        for (name, expected) in [
            ("orders", "orders"),
            ("orders.XLSX", "orders"),
            ("orders 2026.12", "orders 2026.12"),
            ("", "data"),
            (".xlsx", "data"),
            ("../../etc/x", "_.._etc_x"),
            ("a\r\nSet-Cookie: b", "a__Set-Cookie_ b"),
            ("a\"; filename=\"b.exe", "a_; filename=_b.exe"),
            ("a\u{202e}b", "a_b"),
            ("Ana's; x", "Ana's; x"),
        ] {
            assert_eq!(disposition(name), simple(expected));
        }
        assert_eq!(
            disposition("Año 'a'.xlsx"),
            simple("A_o 'a'") + "; filename*=UTF-8''A%C3%B1o%20%27a%27.xlsx"
        );
        assert_eq!(
            disposition("100%25"),
            simple("100_25") + "; filename*=UTF-8''100%2525.xlsx"
        );
        let long = disposition(&"ñ".repeat(300));
        assert_eq!(long.matches("%C3%B1").count(), FILE_LENGTH / 2);
        for c in (0..0x3000).filter_map(char::from_u32) {
            let header = disposition(&format!("a{c}b"));
            assert!(header::HeaderValue::from_str(&header).is_ok(), "{c:?}");
            assert_eq!(header.matches('"').count(), 2, "{c:?}");
        }
    }

    #[tokio::test]
    async fn too_many_rows_are_not_a_file() {
        let row = || [Cell::integer(1)];
        let three = one_column().max_rows(2).rows([row(), row(), row()]);
        // The third one isn't even kept.
        assert_eq!(three.rows.len(), 2);
        // Nor does it matter if the limit is changed later.
        for file in [
            three.clone(),
            three.clone().max_rows(10),
            one_column().row(row()).row(row()).row(row()).max_rows(2),
            one_column().max_rows(2).rows(std::iter::repeat_with(row)),
        ] {
            let error = file.clone().bytes().await.unwrap_err().to_string();
            assert!(error.contains("more than"), "{error}");
            let answer = file.too_many_text("Filter them.").download().await.unwrap();
            assert_eq!(answer.status(), StatusCode::UNPROCESSABLE_ENTITY);
            assert!(!answer.headers().contains_key(header::CONTENT_DISPOSITION));
            let text = axum::body::to_bytes(answer.into_body(), 100).await.unwrap();
            assert_eq!(text, "Filter them.");
        }
        assert_eq!(one_column().max_rows(usize::MAX).max_rows, EXCEL_ROWS);
        let two = one_column().max_rows(2).rows([row(), row()]);
        assert_eq!(two.download().await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_mistake_is_an_error() {
        let error = async |file: Excel| file.download().await.unwrap_err().to_string();
        assert!(error(Excel::new("x")).await.contains("no columns"));
        let wide = one_column()
            .row([Cell::empty()])
            .row([Cell::empty(), Cell::empty()]);
        let text = error(wide).await;
        assert!(text.contains("row 2 has 2 cells, for 1 columns"), "{text}");
        for columns in [16_385, 65_537] {
            let mut wide = Excel::new("x");
            for _ in 0..columns {
                wide = wide.column("", 0);
            }
            assert!(error(wide).await.contains("limit"));
        }
    }

    #[tokio::test]
    async fn answers_with_a_download() {
        let empty = one_column().download().await.unwrap();
        assert_eq!(empty.headers()[header::CONTENT_TYPE], KIND);
        let name = &empty.headers()[header::CONTENT_DISPOSITION];
        assert_eq!(name, "attachment; filename=\"x.xlsx\"");
        let content = axum::body::to_bytes(empty.into_body(), usize::MAX).await;
        assert!(content.unwrap().starts_with(b"PK"));
        let secret = one_column().row([Cell::text("secret")]);
        assert!(!format!("{secret:?}").contains("secret"));
    }
}
