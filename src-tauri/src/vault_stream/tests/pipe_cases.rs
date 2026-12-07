use std::io::{Read, Write};

use crate::vault_stream::pipe;

#[test]
fn bytes_written_arrive_in_order_and_the_stream_ends_when_the_writer_is_dropped() {
    let (mut writer, mut reader) = pipe();
    let sent = super::pattern(1_000_000);
    let to_send = sent.clone();
    let producer = std::thread::spawn(move || {
        writer.write_all(&to_send).unwrap();
    });

    let mut received = Vec::new();
    reader.read_to_end(&mut received).unwrap();
    producer.join().unwrap();

    assert_eq!(received, sent);
}

#[test]
fn a_failure_of_the_writer_reaches_the_reader_as_an_error() {
    let (mut writer, mut reader) = pipe();
    writer.write_all(b"partial").unwrap();
    writer.fail(std::io::Error::other("the source broke"));

    let mut received = Vec::new();
    let error = reader.read_to_end(&mut received).unwrap_err();

    assert!(error.to_string().contains("the source broke"));
}

#[test]
fn a_writer_whose_reader_is_gone_stops_instead_of_filling_memory() {
    let (mut writer, reader) = pipe();
    drop(reader);

    let block = vec![7u8; 256 * 1024];
    let outcome = (0..64).try_for_each(|_| writer.write_all(&block));

    assert!(outcome.is_err());
}
