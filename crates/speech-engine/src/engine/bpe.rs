//! Words into the tokens of the tagger.
//!
//! The table is `tokens.npz`, made from the tagger's own list of tokens: which
//! two next to each other are joined, in the order that was learnt, and which
//! token a letter or a byte is.

/// What a word begins with, in place of the space before it.
const START: char = '\u{2581}';

/// Of a longer word only so many letters are looked at. It is no word.
const MOST_LETTERS: usize = 1024;

pub struct Bpe {
    /// Two tokens in one number, sorted; which was learnt when; and what they become.
    pairs: Vec<u64>,
    ranks: Vec<u32>,
    merged: Vec<u32>,
    letters: Vec<u32>,
    letter_ids: Vec<u32>,
    bytes: Vec<u32>,
}

impl Bpe {
    /// From the bytes of the table, or `None` when it is damaged.
    pub fn read(table: &[u8]) -> Option<Self> {
        let narrow = |name| {
            let (numbers, []) = array(table, name, "'<u4'")?.as_chunks() else {
                return None;
            };
            Some(
                numbers
                    .iter()
                    .map(|four| u32::from_le_bytes(*four))
                    .collect(),
            )
        };
        let (pairs, []) = array(table, "pairs", "'<u8'")?.as_chunks() else {
            return None;
        };
        let read = Self {
            pairs: pairs.iter().map(|each| u64::from_le_bytes(*each)).collect(),
            ranks: narrow("ranks")?,
            merged: narrow("merged")?,
            letters: narrow("letters")?,
            letter_ids: narrow("letter_ids")?,
            bytes: narrow("bytes")?,
        };
        let whole = read.pairs.len() == read.ranks.len()
            && read.pairs.len() == read.merged.len()
            && read.letters.len() == read.letter_ids.len()
            && read.bytes.len() == 256
            && read.pairs.is_sorted()
            && read.letters.is_sorted();
        whole.then_some(read)
    }

    /// The tokens of a word without white space.
    pub fn tokens(&self, word: &str) -> Vec<u32> {
        let start = (!word.starts_with(START)).then_some(START);
        let mut tokens = Vec::with_capacity(word.len() + 1);
        for letter in start.into_iter().chain(word.chars().take(MOST_LETTERS)) {
            match self.letters.binary_search(&u32::from(letter)) {
                Ok(at) => tokens.push(self.letter_ids[at]),
                Err(_) => {
                    let mut room = [0; 4];
                    let bytes = letter.encode_utf8(&mut room).bytes();
                    tokens.extend(bytes.map(|byte| self.bytes[usize::from(byte)]));
                }
            }
        }
        // The pair that was learnt first is joined first, and the leftmost of those alike.
        while let Some((_, at, joined)) = tokens
            .windows(2)
            .enumerate()
            .filter_map(|(at, two)| self.joined(two[0], two[1]).map(|(rank, to)| (rank, at, to)))
            .min()
        {
            tokens[at] = joined;
            tokens.remove(at + 1);
        }
        tokens
    }

    /// When the two were learnt, and what they become.
    fn joined(&self, left: u32, right: u32) -> Option<(u32, u32)> {
        let pair = u64::from(left) << 32 | u64::from(right);
        let at = self.pairs.binary_search(&pair).ok()?;
        Some((self.ranks[at], self.merged[at]))
    }
}

/// The bytes of one array of a file as `numpy.savez` writes it: a ZIP archive
/// whose files are not compressed, each a header of text and then the numbers.
fn array<'a>(table: &'a [u8], name: &str, kind: &str) -> Option<&'a [u8]> {
    let two = |at: usize| {
        Some(usize::from(u16::from_le_bytes(
            *table.get(at..)?.first_chunk()?,
        )))
    };
    let four = |at: usize| Some(u32::from_le_bytes(*table.get(at..)?.first_chunk()?));
    let eight =
        |at: usize| usize::try_from(u64::from_le_bytes(*table.get(at..)?.first_chunk()?)).ok();

    let mut at = 0;
    while table.get(at..)?.starts_with(b"PK\x03\x04") {
        let compressed = two(at + 8)? != 0;
        let (named, extra) = (at + 30, at + 30 + two(at + 26)?);
        let begins = extra + two(at + 28)?;
        let size = match four(at + 18)? {
            // It is in the extra field, after its kind, its length and the size without compression.
            u32::MAX if two(extra)? == 1 => eight(extra + 12)?,
            size => size as usize,
        };
        let file = table.get(begins..begins.checked_add(size)?)?;
        if table.get(named..extra)?.strip_suffix(b".npy") == Some(name.as_bytes()) {
            let header = 10 + usize::from(u16::from_le_bytes(*file.get(8..)?.first_chunk()?));
            let told = str::from_utf8(file.get(10..header)?).ok()?;
            let known = !compressed && file.starts_with(b"\x93NUMPY\x01") && told.contains(kind);
            return known.then(|| &file[header..]);
        }
        at = begins + size;
    }
    None
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A table as numpy writes it, of the letters a to d, `START` and every byte.
    pub fn table() -> Vec<u8> {
        let wide = |numbers: &[u64]| {
            numbers
                .iter()
                .flat_map(|n| n.to_le_bytes())
                .collect::<Vec<u8>>()
        };
        let narrow = |numbers: &[u32]| {
            numbers
                .iter()
                .flat_map(|n| n.to_le_bytes())
                .collect::<Vec<u8>>()
        };
        let pair = |left: u64, right: u64| left << 32 | right;
        let bytes: Vec<u32> = (1_000..1_256).collect();
        // a is 1, b 2, c 3, d 4 and the start 9; "bc" is 10, "ab" 11, "aa" 12 and the start with "bc" 13.
        [
            file(
                "pairs",
                "<u8",
                &wide(&[pair(1, 1), pair(1, 2), pair(2, 3), pair(9, 10)]),
            ),
            file("ranks", "<u4", &narrow(&[3, 1, 0, 2])),
            file("merged", "<u4", &narrow(&[12, 11, 10, 13])),
            file("letters", "<u4", &narrow(&[97, 98, 99, 100, 0x2581])),
            file("letter_ids", "<u4", &narrow(&[1, 2, 3, 4, 9])),
            file("bytes", "<u4", &narrow(&bytes)),
        ]
        .concat()
    }

    fn file(name: &str, kind: &str, numbers: &[u8]) -> Vec<u8> {
        let header = format!("{{'descr': '{kind}', 'fortran_order': False, 'shape': (1,), }}\n");
        let mut npy = b"\x93NUMPY\x01\x00".to_vec();
        npy.extend((header.len() as u16).to_le_bytes());
        npy.extend(header.as_bytes());
        npy.extend(numbers);
        let name = format!("{name}.npy");
        let mut zip = b"PK\x03\x04".to_vec();
        zip.extend([0; 14]);
        zip.extend([0xff; 8]);
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend(20_u16.to_le_bytes());
        zip.extend(name.as_bytes());
        zip.extend([1, 0, 16, 0]);
        zip.extend((npy.len() as u64).to_le_bytes());
        zip.extend((npy.len() as u64).to_le_bytes());
        zip.extend(npy);
        zip
    }

    #[test]
    fn what_was_learnt_first_is_joined_first_and_the_leftmost_of_those_alike() {
        let bpe = Bpe::read(&table()).unwrap();
        // "bc" comes before "ab".
        assert_eq!(bpe.tokens("abc"), [9, 1, 10]);
        assert_eq!(bpe.tokens("bcd"), [13, 4]);
        assert_eq!(bpe.tokens("aaa"), [9, 12, 1]);
        assert_eq!(bpe.tokens("\u{2581}bc"), [13]);
        assert_eq!(bpe.tokens(""), [9]);
    }

    #[test]
    fn a_letter_the_table_does_not_have_is_its_bytes() {
        let bpe = Bpe::read(&table()).unwrap();
        assert_eq!(bpe.tokens("dé"), [9, 4, 1_000 + 0xc3, 1_000 + 0xa9]);
    }

    #[test]
    fn a_word_of_any_length_ends() {
        let bpe = Bpe::read(&table()).unwrap();
        assert_eq!(bpe.tokens(&"d".repeat(200_000)).len(), MOST_LETTERS + 1);
    }

    #[test]
    fn a_table_that_is_cut_off_or_damaged_is_none() {
        let whole = table();
        for end in 0..whole.len() {
            assert!(Bpe::read(&whole[..end]).is_none(), "cut at {end}");
        }
        let mut wrong = whole;
        wrong[8] = 8;
        assert!(Bpe::read(&wrong).is_none(), "a compressed one");
    }
}
