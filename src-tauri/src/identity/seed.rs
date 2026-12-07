use bip39::{Language, Mnemonic};

pub fn generate_seed_phrase() -> Result<String, String> {
    let mut entropy = [0u8; 32]; // 256 bits = 24 words
    rand::fill(&mut entropy);
    let mnemonic = Mnemonic::from_entropy_in(Language::English, &entropy)
        .map_err(|e| format!("Failed to generate mnemonic: {e}"))?;
    Ok(mnemonic.to_string())
}

pub fn validate_seed_phrase(phrase: &str) -> Result<(), String> {
    Mnemonic::parse_in(Language::English, phrase)
        .map_err(|e| format!("Invalid seed phrase: {e}"))?;
    Ok(())
}

pub fn mnemonic_to_seed(phrase: &str) -> Result<[u8; 64], String> {
    let mnemonic = Mnemonic::parse_in(Language::English, phrase)
        .map_err(|e| format!("Invalid seed phrase: {e}"))?;
    Ok(mnemonic.to_seed(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABANDON_PHRASE: &str =
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    #[test]
    fn derives_the_standard_bip39_seed() {
        let seed = mnemonic_to_seed(ABANDON_PHRASE).unwrap();
        assert_eq!(
            hex::encode(seed),
            "5eb00bbddcf069084889a8ab9155568165f5c453ccb85e70811aaed6f6da5fc19a5ac40b389cd370d086206dec8aa6c43daea6690f20ad3d8d48b2d2ce9e38e4"
        );
    }

    #[test]
    fn generated_phrases_are_valid_twenty_four_word_mnemonics() {
        let phrase = generate_seed_phrase().unwrap();
        assert_eq!(phrase.split_whitespace().count(), 24);
        validate_seed_phrase(&phrase).unwrap();
    }
}
