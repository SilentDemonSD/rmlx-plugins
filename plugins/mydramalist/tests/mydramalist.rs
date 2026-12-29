//! Runs the built plugin on recorded answers: a search lists dramas, and a pick sends the card.

#![cfg(test)]

use std::path::Path;

use rmlx_plugin_template::types::{Action, ButtonPress, Invocation};
use rmlx_plugin_template::{Mock, build};

const API: &str = "https://kuryana.vercel.app";

#[tokio::test]
async fn the_list_then_the_picked_card() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "mydramalist").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    let recorded = |name: &str| std::fs::read(dir.join("tests/answers").join(name)).unwrap();
    mock.fakes.answer(&format!("{API}/search/q/moving"), recorded("search.json"));
    mock.fakes.answer(&format!("{API}/id/746993-moving"), recorded("drama.json"));
    mock.fakes.answer(&format!("{API}/id/58953"), recorded("drama.json"));
    let invocation = Invocation { command: "mdl".into(), args: "moving".into(), user: 7, attachment: None };

    let list = mock.invoke(&invocation, None).await.unwrap().unwrap();
    assert_eq!(list.text, "<b><i>Dramas found on MyDramaList</i></b>");
    let buttons: Vec<(&str, &str)> =
        list.buttons.iter().flatten().map(|b| (b.text.as_str(), b.data.as_str())).collect();
    assert_eq!(
        buttons,
        [
            ("Moving (2023)", "mydramalist:drama:746993-moving"),
            ("The Moving Castle (2019)", "mydramalist:drama:58953"),
            ("Close", "mydramalist:close"),
        ],
        "a slug past 64 bytes goes as its id"
    );

    let press = ButtonPress { data: "mydramalist:drama:746993-moving".into(), user: 7 };
    let response = mock.press(&press).await.unwrap().unwrap();
    let [Action::Send(card), Action::Delete] = response.actions.as_slice() else { panic!("{:?}", response.actions) };
    assert_eq!(card.photo.as_deref(), Some("https://i.mydramalist.com/YOKLvf.jpg?v=1"), "the larger poster");
    assert_eq!(
        card.text,
        "<b>Title:</b> Moving\n<b>Also Known As:</b> Moving, Mubing\n<b>Rating ⭐️:</b> <i>8.7 / 10</i>\n\
         <b>Release Info:</b> Aug 9, 2023 - Sep 20, 2023\n\
         <b>Genre:</b> 🚀 #Action, 🗡 #Thriller, 🧳 #Mystery, 🫧 #Fantasy\n\
         <b>MyDramaList URL:</b> https://mydramalist.com/746993-moving\n<b>Country of Origin:</b> #South_Korea\n\n\
         <b>Story Line:</b> Kim Bong Seok, Jang Hui Soo and Lee Gang Hoon are high school students who hide their \
         superhuman abilities from the world, while their parents carry secrets of their own from the past.\n\n\
         <a href=\"https://mydramalist.com/746993-moving\">Read More ...</a>"
    );

    let none = Invocation { args: "nothing".into(), ..invocation.clone() };
    let empty = mock.invoke(&none, None).await.unwrap().unwrap();
    assert_eq!(empty.text, "<i>No results found. Try a different title.</i>");
    let drama = String::from_utf8(recorded("drama.json")).unwrap().replace("Moving", "A <b> & B");
    mock.fakes.answers.clear();
    mock.fakes.answer(&format!("{API}/id/746993-moving"), drama);
    let response = mock.press(&press).await.unwrap().unwrap();
    let [Action::Send(card), Action::Delete] = response.actions.as_slice() else { panic!("{:?}", response.actions) };
    assert!(card.text.starts_with("<b>Title:</b> A &lt;b&gt; &amp; B\n"), "{}", card.text);

    mock.fakes.answers.clear();
    mock.fakes.answer(&format!("{API}/search/q/moving"), recorded("search.json"));
    mock.fakes.answer(&format!("{API}/id/746993-moving"), recorded("drama.json"));
    mock.fakes.answer(&format!("{API}/id/58953"), recorded("drama.json"));
    mock.check_command(&invocation).await.unwrap();
}
