//! Runs the built plugin on recorded IMDb answers: a search lists titles, and a pick sends the card.

#![cfg(test)]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::types::{Action, ButtonPress, Invocation};
use rmlx_plugin_template::{Answer, Mock, build};

fn graphql(mock: &mut Mock, body: Vec<u8>) {
    let url = "https://api.graphql.imdb.com/".into();
    mock.fakes.answers = vec![Answer { method: Method::Post, url, status: 200, headers: Vec::new(), body }];
}

fn invocation(args: &str) -> Invocation {
    Invocation { command: "imdb".into(), args: args.into(), user: 7, attachment: None }
}

#[tokio::test]
async fn a_search_lists_titles_and_a_pick_sends_the_card() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "imdb").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    let recorded = |name: &str| std::fs::read(dir.join("tests/answers").join(name)).unwrap();

    graphql(&mut mock, recorded("search.json"));
    let list = mock.invoke(&invocation("Inception 2010"), None).await.unwrap().unwrap();
    assert_eq!(list.text, "<b><i>Search Results found on IMDb.com</i></b>");
    let buttons: Vec<(&str, &str)> =
        list.buttons.iter().flatten().map(|b| (b.text.as_str(), b.data.as_str())).collect();
    assert_eq!(buttons, [("Inception (2010)", "imdb:movie:1375666"), ("Close", "imdb:close")], "2010's movies only");

    graphql(&mut mock, recorded("title.json"));
    let direct = mock.invoke(&invocation("https://www.imdb.com/title/tt1375666/"), None).await.unwrap().unwrap();
    assert_eq!(direct.buttons[0][0].data, "imdb:movie:1375666", "a tt id skips the search");

    let press = ButtonPress { data: "imdb:movie:1375666".into(), user: 7 };
    let response = mock.press(&press).await.unwrap().unwrap();
    let [Action::Send(card), Action::Delete] = response.actions.as_slice() else { panic!("{:?}", response.actions) };
    assert_eq!(
        card.photo.as_deref(),
        Some("https://m.media-amazon.com/images/M/MV5BMjAxMzY3NjcxNF5BMl5BanBnXkFtZTcwNTI5OTM0Mw@@._V1_.jpg")
    );
    assert_eq!(
        card.text,
        "<b>Title: </b> Inception [2010]\n<b>Also Known As:</b> Inception, El origen, Origen ...\n\
         <b>Rating ⭐️:</b> <i>8.8 / 10</i>\n\
         <b>Release Info: </b> <a href=\"https://www.imdb.com/title/tt1375666/releaseinfo\">2010-07-16</a>\n\
         <b>Genre: </b>🚀 #Action, 🌋 #Adventure, 🌠 #Sci_Fi, 🗡 #Thriller\n\
         <b>IMDb URL:</b> https://www.imdb.com/title/tt1375666/\n<b>Language: </b>#English, #Japanese, #French\n\
         <b>Country of Origin : </b> #United_States, #United_Kingdom\n\n\
         <b>Story Line: </b><code>A thief who steals corporate secrets through the use of dream-sharing technology is \
         given the inverse task of planting an idea into the mind of a C.E.O., but his tragic past may doom the project \
         and his team to disaster.</code>\n\n\
         <a href=\"https://www.imdb.com/title/tt1375666/fullcredits#cast\">Read More ...</a>\n\n\
         <a href=\"https://www.imdb.com/video/vi2959588889\">IMDb Trailer</a>"
    );
    assert_eq!(card.buttons[0][0].data, "imdb:close");
    mock.check_command(&invocation("tt1375666")).await.unwrap();

    let two = r#"{"data":{"mainSearch":{"edges":[
        {"node":{"entity":{"id":"tt1","titleType":{"id":"movie"},"releaseYear":{"year":2010}}}},
        {"node":{"entity":{"id":"tt2","titleType":{"id":"movie"},"releaseYear":{"year":2019}}}}]}}}"#;
    graphql(&mut mock, two.into());
    let year = mock.invoke(&invocation("2010"), None).await.unwrap().unwrap();
    assert!(year.buttons.len() > 2, "a year alone is a title, not a filter: {:?}", year.buttons);

    let title = String::from_utf8(recorded("title.json")).unwrap().replace("Inception", "A <b> & B");
    graphql(&mut mock, title.into_bytes());
    let response = mock.press(&press).await.unwrap().unwrap();
    let [Action::Send(card), Action::Delete] = response.actions.as_slice() else { panic!("{:?}", response.actions) };
    assert!(card.text.starts_with("<b>Title: </b> A &lt;b&gt; &amp; B [2010]"), "{}", card.text);

    graphql(&mut mock, br#"{"data":{"title":null}}"#.to_vec());
    let missing = mock.invoke(&invocation("tt0000001"), None).await.unwrap().unwrap();
    assert_eq!(missing.text, "<i>No Results Found</i>");
    mock.fakes.answers.clear();
    let nothing = mock.invoke(&invocation("zzzz"), None).await.unwrap().unwrap();
    assert_eq!(nothing.text, "<i>No Results Found</i>, Try Again or Use <b>Title ID</b>");
}
