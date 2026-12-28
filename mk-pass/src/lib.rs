#![doc = include_str!("../README.md")]
#![doc(
    html_logo_url = "https://raw.githubusercontent.com/2bndy5/mk-pass/refs/heads/main/docs/docs/images/key-large.png"
)]
#![doc(
    html_favicon_url = "https://github.com/2bndy5/mk-pass/raw/main/docs/docs/images/favicon.ico"
)]
use rand::prelude::*;
mod helpers;
use helpers::{CharKind, CountTypesUsed};
pub use helpers::{
    DECIMAL, HEX_LOWERCASE, HEX_UPPERCASE, LOWERCASE, SPECIAL_CHARACTERS, UPPERCASE,
};
mod config;
pub use config::PasswordRequirements;

#[cfg(feature = "clap")]
pub use clap;

/// Split the number of letters to use between the lowercase and uppercase letter types.
///
/// The letters are split as evenly as possible, but neither letter type is allowed to
/// contribute more characters than `cap_lowercase` (or `cap_uppercase`) allows.
/// If one letter type runs out of available characters, then the other letter type
/// borrows the remaining letters when possible.
fn letter_budgets(max_letters: u16, cap_lowercase: u16, cap_uppercase: u16) -> (u16, u16) {
    let mut max_lowercase = (max_letters / 2).min(cap_lowercase);
    let mut max_uppercase = (max_letters - max_letters / 2).min(cap_uppercase);
    if max_lowercase + max_uppercase < max_letters {
        // borrow the remaining letters from either letter type when possible
        //
        // NOTE: `PasswordRequirements::validate()` never lets `max_letters` exceed the
        // combined capacity of both letter types, so this branch is only a guard against
        // future changes to that method. It is exercised by the unit tests below.
        max_lowercase = (max_letters - max_uppercase).min(cap_lowercase);
        max_uppercase = (max_letters - max_lowercase).min(cap_uppercase);
    }
    (max_lowercase, max_uppercase)
}

/// Drop the letter types that cannot contribute any characters to a password.
fn prune_letter_kinds(
    mut available: Vec<CharKind>,
    max_lowercase: u16,
    max_uppercase: u16,
) -> Vec<CharKind> {
    if max_lowercase == 0 {
        available = CharKind::pop_kind(available, &CharKind::Lowercase);
    }
    if max_uppercase == 0 {
        available = CharKind::pop_kind(available, &CharKind::Uppercase);
    }
    available
}

/// Generate a password given the constraints specified by `config`.
///
/// This function will invoke [`PasswordRequirements::validate()`] to
/// ensure basic password requirements are met.
pub fn generate_password(config: PasswordRequirements) -> String {
    let config = config.validate();
    let len = config.length as usize;
    let mut rng = rand::rng();
    let mut password = String::with_capacity(len);

    let mut used_types = CountTypesUsed::default();
    let mut available_types = vec![CharKind::Uppercase, CharKind::Lowercase];
    if config.specials > 0 {
        available_types.push(CharKind::Special);
    }
    if config.decimal > 0 {
        available_types.push(CharKind::Decimal);
    }
    let max_letters = len as u16 - config.decimal - config.specials;
    let (max_lowercase, max_uppercase) = if config.allow_repeats {
        (max_letters / 2, max_letters - max_letters / 2)
    } else {
        // Each letter type can only contribute as many characters as it has
        // available (hexadecimal letters drastically reduce that amount).
        let (cap_lowercase, cap_uppercase) = if config.hex_letters {
            (HEX_LOWERCASE.len() as u16, HEX_UPPERCASE.len() as u16)
        } else {
            (LOWERCASE.len() as u16, UPPERCASE.len() as u16)
        };
        let (max_lowercase, max_uppercase) =
            letter_budgets(max_letters, cap_lowercase, cap_uppercase);
        available_types = prune_letter_kinds(available_types, max_lowercase, max_uppercase);
        (max_lowercase, max_uppercase)
    };
    #[cfg(test)]
    {
        println!("max_lowers: {max_lowercase}, max_uppers: {max_uppercase}");
    }

    let mut pass_chars = vec!['\n'; len];

    let start = if config.first_is_letter {
        let letter_types = [CharKind::Lowercase, CharKind::Uppercase];
        let sample_kind = letter_types[rng.random_range(0..letter_types.len())];
        let sample_set = sample_kind.into_sample(config.hex_letters);
        pass_chars[0] = sample_set[rng.random_range(0..sample_set.len())];
        match sample_kind {
            CharKind::Lowercase => {
                used_types.lowercase += 1;
                if used_types.lowercase == max_lowercase {
                    available_types = CharKind::pop_kind(available_types, &sample_kind);
                }
            }
            _ => {
                used_types.uppercase += 1;
                if used_types.uppercase == max_uppercase {
                    available_types = CharKind::pop_kind(available_types, &sample_kind);
                }
            }
        }
        1
    } else {
        0
    };
    let mut positions = (start..len).collect::<Vec<usize>>();

    for _ in start..len {
        debug_assert!(!available_types.is_empty());
        // pick a sample set from which to pick a character
        let kind = available_types[rng.random_range(0..available_types.len())];
        match kind {
            CharKind::Lowercase => {
                used_types.lowercase += 1;
                #[cfg(test)]
                {
                    println!("used lowers: {}", used_types.lowercase);
                }
                if used_types.lowercase == max_lowercase {
                    available_types = CharKind::pop_kind(available_types, &kind);
                }
            }
            CharKind::Uppercase => {
                used_types.uppercase += 1;
                #[cfg(test)]
                {
                    println!("used uppers: {}", used_types.uppercase);
                }
                if used_types.uppercase == max_uppercase {
                    available_types = CharKind::pop_kind(available_types, &kind);
                }
            }
            CharKind::Decimal => {
                used_types.number += 1;
                if used_types.number == config.decimal {
                    available_types = CharKind::pop_kind(available_types, &kind);
                }
            }
            CharKind::Special => {
                used_types.special += 1;
                if used_types.special == config.specials {
                    available_types = CharKind::pop_kind(available_types, &kind);
                }
            }
        }

        // now generate character from selected sample set
        let sample = kind.into_sample(config.hex_letters);
        let mut rand_index = rng.random_range(0..sample.len());
        if !config.allow_repeats {
            while pass_chars.contains(&sample[rand_index]) {
                rand_index = rng.random_range(0..sample.len());
            }
        }

        // now pick an index in the password that hasn't been used
        let rnd_pos = rng.random_range(0..positions.len());
        let pos = positions.remove(rnd_pos);
        pass_chars[pos] = sample[rand_index];
    }

    for ch in pass_chars {
        password.push(ch);
    }
    password
}

#[cfg(test)]
mod test {
    use super::{PasswordRequirements, generate_password, letter_budgets, prune_letter_kinds};
    use crate::helpers::{
        CharKind, DECIMAL, HEX_LOWERCASE, HEX_UPPERCASE, LOWERCASE, SPECIAL_CHARACTERS, UPPERCASE,
    };

    fn count(output: &str) -> (usize, usize, usize, usize, usize) {
        let (mut uppers, mut lowers, mut decimal, mut specials) = (0, 0, 0, 0);
        let mut repeats = vec![];
        for (i, ch) in output.char_indices() {
            if LOWERCASE.contains(&ch) {
                lowers += 1;
            } else if UPPERCASE.contains(&ch) {
                uppers += 1;
            } else if DECIMAL.contains(&ch) {
                decimal += 1;
            } else if SPECIAL_CHARACTERS.contains(&ch) {
                specials += 1;
            }
            if output[0..i].contains(ch) && !repeats.contains(&ch) {
                repeats.push(ch);
            }
        }
        let repeats = repeats.len();
        println!(
            "decimal: {decimal}, uppercase: {uppers}, lowercase: {lowers}, special: {specials}, repeats: {repeats}"
        );
        (uppers, lowers, decimal, specials, repeats)
    }

    fn gen_pass(config: PasswordRequirements) {
        let password = generate_password(config);
        println!("Generated password: {password}");
        assert_eq!(password.len(), config.length as usize);
        let (uppers, lowers, decimal, specials, repeats) = count(&password);
        assert_eq!(decimal, config.decimal as usize);
        assert_eq!(specials, config.specials as usize);
        let letters = (config.length - config.specials - config.decimal) as usize;
        assert_eq!(letters, uppers + lowers);
        assert_eq!(repeats > 0, config.allow_repeats);
        if config.first_is_letter {
            let first = password.chars().next().unwrap();
            assert!(LOWERCASE.contains(&first) || UPPERCASE.contains(&first));
        }
    }

    #[test]
    fn special_4() {
        let config = PasswordRequirements {
            specials: 4,
            ..Default::default()
        };
        gen_pass(config);
    }

    #[test]
    fn no_special() {
        let config = PasswordRequirements {
            specials: 0,
            ..Default::default()
        };
        gen_pass(config);
    }

    #[test]
    fn no_first_is_letter() {
        // NOTE: there's no way to adequately test the randomness of the first char.
        let config = PasswordRequirements {
            first_is_letter: false,
            ..Default::default()
        };
        gen_pass(config);
    }

    #[test]
    fn no_decimal() {
        let config = PasswordRequirements {
            decimal: 0,
            ..Default::default()
        };
        gen_pass(config);
    }

    #[test]
    fn allow_repeats() {
        let config = PasswordRequirements {
            allow_repeats: true,
            decimal: 18,
            length: 20,
            specials: 0,
            ..Default::default()
        };
        gen_pass(config);
    }

    /// Asserts that all alphabetical characters in `password` are hexadecimal letters.
    fn assert_hex_letters(password: &str) {
        for ch in password.chars() {
            if ch.is_ascii_alphabetic() {
                assert!(
                    ch.is_ascii_hexdigit(), // spell-checker: disable-line
                    "{password} contains a non-hexadecimal letter"
                );
            }
        }
    }

    #[test]
    fn hex_letters() {
        let config = PasswordRequirements {
            length: 12,
            decimal: 0,
            specials: 0,
            hex_letters: true,
            ..Default::default()
        };
        // 6 uppercase + 6 lowercase hexadecimal letters are available
        assert_eq!(config.validate().length, 12);
        for _ in 0..16 {
            let password = generate_password(config);
            println!("Generated password: {password}");
            assert_eq!(password.len(), 12);
            assert_hex_letters(&password);
            // no character is repeated
            let mut unique = password.chars().collect::<Vec<char>>();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), 12);
            // the first character is a hexadecimal letter
            let first = password.chars().next().unwrap();
            assert!(HEX_LOWERCASE.contains(&first) || HEX_UPPERCASE.contains(&first));
        }
    }

    #[test]
    fn hex_letters_max_length() {
        let config = PasswordRequirements {
            length: 30,
            decimal: 2,
            specials: 0,
            hex_letters: true,
            ..Default::default()
        };
        // 12 hexadecimal letters + 2 decimal integers
        assert_eq!(config.validate().length, 14);
        for _ in 0..16 {
            let password = generate_password(config);
            println!("Generated password: {password}");
            assert_eq!(password.len(), 14);
            assert_hex_letters(&password);
            let (uppers, lowers, decimal, specials, _) = count(&password);
            assert_eq!(decimal, 2);
            assert_eq!(specials, 0);
            assert_eq!(uppers + lowers, 12);
        }
    }

    #[test]
    fn hex_letters_allow_repeats() {
        let config = PasswordRequirements {
            length: 40,
            decimal: 1,
            specials: 1,
            allow_repeats: true,
            hex_letters: true,
            ..Default::default()
        };
        // repetitions relax the maximum length
        assert_eq!(config.validate().length, 40);
        for _ in 0..16 {
            let password = generate_password(config);
            println!("Generated password: {password}");
            assert_eq!(password.len(), 40);
            assert_hex_letters(&password);
        }
    }

    #[test]
    fn letter_budgets_split_evenly() {
        // enough capacity in both letter types to satisfy `max_letters`
        assert_eq!(letter_budgets(2, 26, 26), (1, 1));
        assert_eq!(letter_budgets(12, 26, 26), (6, 6));
        assert_eq!(letter_budgets(11, 6, 6), (5, 6));
    }

    #[test]
    fn letter_budgets_borrow_from_the_other_letter_type() {
        // the lowercase set is too small, so the uppercase set borrows the rest
        assert_eq!(letter_budgets(10, 2, 26), (2, 8));
        // the uppercase set is too small, so the lowercase set borrows the rest
        assert_eq!(letter_budgets(10, 26, 3), (7, 3));
    }

    #[test]
    fn prune_unused_letter_kinds() {
        let kinds = vec![CharKind::Uppercase, CharKind::Lowercase];
        // both letter types are used
        assert_eq!(prune_letter_kinds(kinds.clone(), 6, 6), kinds);
        // no lowercase letters are used
        assert_eq!(
            prune_letter_kinds(kinds.clone(), 0, 6),
            vec![CharKind::Uppercase]
        );
        // no uppercase letters are used
        assert_eq!(
            prune_letter_kinds(kinds.clone(), 6, 0),
            vec![CharKind::Lowercase]
        );
    }

    #[test]
    fn hex_letters_disabled_by_default() {
        assert!(!PasswordRequirements::default().hex_letters);
        assert_eq!(PasswordRequirements::default().validate().length, 16);
    }

    /// This is a hacky way to ensure complete coverage about the first character kind.
    ///
    /// It basically keeps generating a password until the first random letter is either
    /// [`UPPERCASE`] or [`LOWERCASE`] as specified by the `lower` parameter.
    ///
    /// Theoretically, this could cause an infinite loop or just run a long time because
    /// we are relying on randomness. However, the condition being tested means the
    /// probability of the randomness is 50:50.
    fn till_first_is(lower: bool) {
        let config = PasswordRequirements {
            specials: 8,
            decimal: 0,
            length: 10,
            ..Default::default()
        };
        let sample_set: &[char] = if lower { &LOWERCASE } else { &UPPERCASE };

        let mut password = generate_password(config);
        while !sample_set.contains(&password.chars().next().unwrap()) {
            password = generate_password(config);
        }
    }

    #[test]
    fn gen_first_lower() {
        till_first_is(true);
    }

    #[test]
    fn gen_first_upper() {
        till_first_is(false);
    }
}
