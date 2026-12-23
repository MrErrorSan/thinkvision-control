//! EDID identification (base block, plus names in CTA-861 extensions). Pure: no I/O.

const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

/// The three-letter PNP id from bytes 8–9; None if too short or a letter is out of range.
pub fn manufacturer(edid: &[u8]) -> Option<String> {
    (edid.len() >= 10).then(|| u16::from_be_bytes([edid[8], edid[9]])).and_then(pnp_letters)
}

/// "HPN3469": the PNP id and product code. None when `edid` isn't one.
pub fn model_id(edid: &[u8]) -> Option<String> {
    if edid.len() < 12 || edid[..8] != HEADER {
        return None;
    }
    Some(format!("{}{:04X}", manufacturer(edid)?, u16::from_le_bytes([edid[10], edid[11]])))
}

/// The monitor's name (descriptor 0xFC): "HP E243".
pub fn name(edid: &[u8]) -> Option<String> {
    descriptor(edid, 0xFC)
}

/// The serial number: descriptor 0xFF, else bytes 12–15 unless they hold a filler.
pub fn serial(edid: &[u8]) -> Option<String> {
    descriptor(edid, 0xFF).or_else(|| {
        let n = u32::from_le_bytes(edid.get(12..16)?.try_into().ok()?);
        (!matches!(n, 0 | 0x0101_0101 | u32::MAX)).then(|| n.to_string())
    })
}

/// True when the 128-byte base block sums to zero, as byte 127 makes it.
pub fn checksum_ok(edid: &[u8]) -> bool {
    edid.len() >= 128 && edid[..128].iter().fold(0u8, |sum, &b| sum.wrapping_add(b)) == 0
}

/// The text of the first 18-byte display descriptor tagged `tag`, in the base block or a CTA-861 extension.
fn descriptor(edid: &[u8], tag: u8) -> Option<String> {
    let base = [54, 72, 90, 108].into_iter().filter_map(|at| edid.get(at..at + 18));
    // A CTA-861 block (tag 0x02) keeps its detailed descriptors from byte 2's offset up to the checksum byte.
    let cta = edid
        .as_chunks::<128>()
        .0
        .iter()
        .skip(1)
        .filter(|b| b[0] == 0x02 && (4..127).contains(&b[2]))
        .flat_map(|b| b[usize::from(b[2])..127].as_chunks::<18>().0.iter().map(|d| d.as_slice()));
    let block = base.chain(cta).find(|b| b[..3] == [0, 0, 0] && b[3] == tag)?;
    let text: String = block[5..].iter().take_while(|&&b| b != b'\n').filter(|b| (0x20..0x7F).contains(*b)).map(|&b| b as char).collect();
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

/// Unpacks a PNP vendor number into its letters: 0x30AE → "LEN". None if a letter is out of range.
pub fn pnp_letters(packed: u16) -> Option<String> {
    [10, 5, 0]
        .iter()
        .map(|shift| match (packed >> shift) & 0x1F {
            v @ 1..=26 => Some(char::from(b'A' + v as u8 - 1)),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two monitors of one model are told apart by the serial, so a filler must not count as one.
    #[test]
    fn reads_model_name_and_serial() {
        let mut e = edid_header(0x22, 0x0E, 0x69, 0x34);
        assert_eq!(model_id(&e).as_deref(), Some("HPN3469"));
        assert_eq!((name(&e), serial(&e)), (None, None));
        e[12..16].copy_from_slice(&[1, 1, 1, 1]);
        assert_eq!(serial(&e), None);
        e[12..16].copy_from_slice(&[5, 0, 0, 0]);
        assert_eq!(serial(&e).as_deref(), Some("5"));
        e[72..90].copy_from_slice(b"\0\0\0\xFC\0HP E243\n     ");
        e[90..108].copy_from_slice(b"\0\0\0\xFF\0CNK1234567\n  ");
        assert_eq!((name(&e).as_deref(), serial(&e).as_deref()), (Some("HP E243"), Some("CNK1234567")));
        assert_eq!(model_id(&e[..8]), None);
    }

    fn edid_header(b8: u8, b9: u8, b10: u8, b11: u8) -> Vec<u8> {
        let mut edid = vec![0u8; 128];
        edid[..12].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, b8, b9, b10, b11]);
        edid
    }

    #[test]
    fn a_corrupt_block_fails_the_checksum() {
        let mut e = edid_header(0x30, 0xAE, 0xA2, 0x62);
        e[127] = 0u8.wrapping_sub(e[..127].iter().fold(0u8, |s, &b| s.wrapping_add(b)));
        assert!(checksum_ok(&e));
        e[20] ^= 0x10;
        assert!(!checksum_ok(&e));
        assert!(!checksum_ok(&e[..127]));
    }

    /// Some monitors put their name only in the CTA-861 extension block.
    #[test]
    fn the_name_is_also_found_in_a_cta_extension() {
        let mut e = edid_header(0x30, 0xAE, 0xA2, 0x62);
        e.resize(256, 0);
        e[128..132].copy_from_slice(&[0x02, 0x03, 0x04, 0x00]);
        e[132 + 18..132 + 36].copy_from_slice(b"\0\0\0\xFC\0P32p-20\n     ");
        assert_eq!(name(&e).as_deref(), Some("P32p-20"));
        e[128] = 0x70; // not a CTA block
        assert_eq!(name(&e), None);
    }

    #[test]
    fn the_maker_comes_from_a_valid_edid_only() {
        assert_eq!(manufacturer(&edid_header(0x30, 0xAE, 0xA2, 0x62)).as_deref(), Some("LEN"));
        assert_eq!(manufacturer(&[0u8; 9]), None);
        assert_eq!(pnp_letters(0x30AE).as_deref(), Some("LEN"));
        assert_eq!(pnp_letters(0), None);
    }
}
