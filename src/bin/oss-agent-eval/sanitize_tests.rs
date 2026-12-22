use crate::sanitize::Sanitizer;
use serde_json::json;

#[test]
fn credentials_with_longer_names_or_schemes_are_removed() {
    for input in [
        "secret_access_key=zz-value",
        "\"token_value\": \"zz-value\"",
        "PASSWORD_HASH: zz-value",
        "Authorization: Basic zz-value",
        "Proxy-Authorization: Digest user=a, response=zz-value",
        "token: Bearer zz-value",
        "api_key = basic zz-value",
    ] {
        let text = Sanitizer::default().text(input);
        assert!(!text.contains("zz-value"), "{input} became {text}");
    }
}

#[test]
fn credentials_under_json_keys_are_removed() {
    let mut value = json!({"env": {"DB_PASSWORD": "zz-value", "secret_access_key": "zz-value"},
        "Proxy-Authorization": "Basic zz-value", "output_tokens": 12, "project": "beluga"});
    Sanitizer::default().value(&mut value);
    assert!(!value.to_string().contains("zz-value"), "{value}");
    assert_eq!(value["output_tokens"], 12);
    assert_eq!(value["project"], "beluga");
}

#[test]
fn quoted_values_are_removed_up_to_their_own_closing_quote() {
    for input in [
        r#"Authorization: Digest username="a", response="zz-value""#,
        r#"Cookie: a="b"; c="zz-value""#,
        r#"{"Authorization": "Digest username=\"a\", response=\"zz-value\""}"#,
        r#"password: "two zz-value""#,
        r#"password='two zz-value'"#,
        r#"{\"password\": \"two zz-value\"}"#,
        r#"secret="a\"b zz-value""#,
        "secret: \"first\nzz-value\"",
        "token=\"cut zz-value",
    ] {
        let text = Sanitizer::default().text(input);
        assert!(!text.contains("zz-value"), "{input} became {text}");
    }
}

#[test]
fn text_after_a_quoted_or_empty_value_is_kept() {
    for input in [
        r#"{"token":"abc","project":"beluga"}"#,
        r#"{\"token\":\"abc\",\"project\":\"beluga\"}"#,
        r#"{"token":"","project":"beluga"}"#,
        r#"{"password":"a\\","project":"beluga"}"#,
        r#"{"secrets":[],"token":5,"project":"beluga"}"#,
    ] {
        let text = Sanitizer::default().text(input);
        assert!(
            text.contains("project") && text.contains("beluga"),
            "{input} became {text}"
        );
    }
}

#[test]
fn everything_under_a_credential_key_is_removed_except_counters() {
    let mut value = json!({
        "password": {"current": "zz-value", "old": ["zz-value", 987654]},
        "tokens": ["zz-value"], "secret": 987654,
        "usage": {"input_tokens": 12, "cacheReadInputTokens": 34},
    });
    Sanitizer::default().value(&mut value);
    let text = value.to_string();
    assert!(
        !text.contains("zz-value") && !text.contains("987654"),
        "{text}"
    );
    assert_eq!(
        value["usage"],
        json!({"input_tokens": 12, "cacheReadInputTokens": 34})
    );
}

#[test]
fn nested_code_url_and_key_block_credentials_are_removed() {
    for input in [
        r#"{"tokens": ["zz-value"]}"#,
        r#"{\"secret\": {\"value\": \"a}\", \"b\": \"zz-value\"}}"#,
        "\"cookies\": [\n  \"zz-value\"\n]",
        r#"password: str = "zz-value""#,
        r#"const apiKey: string = "zz-value";"#,
        r#"'password' => 'zz-value'"#,
        r#"password=r"zz-value""#,
        r#"os.environ["OPENAI_API_KEY"] = "zz-value""#,
        "private_key: zz-value",
        "API key: zz-value",
        r#"let token: &'static str = "zz-value";"#,
        r#"const token: string | null = "zz-value";"#,
        r#"let password: Option<&str> = Some("zz-value");"#,
        r#"password = os.getenv("PASSWORD", "zz-value")"#,
        "**Password:** zz-value",
        "- **API_KEY**: zz-value",
        "`password`: `zz-value`",
        "tool --token zz-value",
        "curl --db-password zz-value x",
        "password: p@ss;zz-value,zz-value",
        "password:\n  zz-value",
        "token: >-\n  zz-value",
        "postgres://user:zz-value@db:5432/x",
        "-----BEGIN RSA PRIVATE KEY-----\nzz-value\n-----END RSA PRIVATE KEY-----",
        "-----BEGIN PRIVATE KEY-----\nzz-value",
    ] {
        let text = Sanitizer::default().text(input);
        assert!(!text.contains("zz-value"), "{input} became {text}");
    }
}

#[test]
fn counters_literals_and_plain_urls_are_kept() {
    for input in [
        r#"{"input_tokens": 12, "output_tokens": 5}"#,
        "output_tokens: 1532",
        r#"{"requires_token":true,"password":null}"#,
        r#"{"token":""}"#,
        "-----BEGIN PRIVATE KEY----- markers are redacted",
        "https://github.com/dasomel/beluga and http://localhost:8080/x",
        "-----BEGIN CERTIFICATE-----",
    ] {
        assert_eq!(Sanitizer::default().text(input), input);
    }
}

#[test]
fn prose_about_credentials_is_kept() {
    let prose = "The token count, basic authorization model and secret scanning are declared.";
    assert_eq!(Sanitizer::default().text(prose), prose);
}

#[test]
fn json_stays_valid_and_keeps_its_other_fields() {
    let inner = json!({"password": "a\"b\\", "tokens": ["C:\\", "b]x"], "secret": {"a": "}"}, "token": 7,
        "input_tokens": 1.5, "answer": "no"});
    let mut text = inner.to_string();
    // The same document as text, then nested in one and two JSON strings.
    for level in 0..3 {
        let clean = Sanitizer::default().text(&text);
        let mut parsed: serde_json::Value = serde_json::from_str(&clean).expect(&clean);
        for _ in 0..level {
            let nested = parsed["log"].as_str().unwrap().to_string();
            parsed = serde_json::from_str(&nested).expect(&nested);
        }
        let expected = json!({"password": "<secret>", "tokens": "<secret>", "secret": "<secret>",
            "token": "<secret>", "input_tokens": 1.5, "answer": "no"});
        assert_eq!(parsed, expected);
        text = json!({ "log": text }).to_string();
    }
}

#[test]
fn long_hostile_input_is_handled_quickly() {
    let started = std::time::Instant::now();
    for unit in [
        "a =",
        "token=x ",
        "token=x\n",
        "\"token\":[",
        "token: \"\n",
        "é password ",
        "tokens=5 ",
        "tokens=5,",
        "input_tokens: 12, ",
        "-----BEGIN ",
        "-----BEGIN PRIVATE KEY----- ",
    ] {
        Sanitizer::default().text(&unit.repeat(40_000));
    }
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
