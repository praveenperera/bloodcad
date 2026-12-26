//! The usual look of a model

use feruscad_lang::format;
use feruscad_lang::source::Source;

fn formatted(text: &str) -> String {
    format(&Source::new("example.fcad", text)).expect("the text can be read")
}

const UGLY: &str = "//!about
///w
input  w:Length=10mm   in 1mm ..= 20mm ;


struct  Hole{at:Point2,radius:Length}
let xs:List<Length> =[1mm,-2mm , w-1mm,(w)-(1mm)]   //note
fn f( a:Length,b : Option< List<Number> > )->Result<Solid>{

  let y=if a>1mm&&!(a<2mm){a}else{-a};let q = xs[0]
  let v = a+
  y
  match kind{ .A(x,..)|.B=>1
  _=>3 }
     box( width:a,
   depth : 2 * -a, height:3mm ,
     center:(0mm,0mm,0mm)
     )?.moved( (1mm,2mm,3mm) )?
  .cut(x)
  // the end
}
";

const NEAT: &str = "//! about
/// w
input w: Length = 10mm in 1mm..=20mm

struct Hole { at: Point2, radius: Length }
let xs: List<Length> = [1mm, -2mm, w - 1mm, (w) - (1mm)] // note
fn f(a: Length, b: Option<List<Number>>) -> Result<Solid> {
    let y = if a > 1mm && !(a < 2mm) { a } else { -a }
    let q = xs[0]
    let v = a +
        y
    match kind { .A(x, ..) | .B => 1
        _ => 3 }
    box(width: a,
        depth: 2 * -a, height: 3mm,
        center: (0mm, 0mm, 0mm)
    )?.moved((1mm, 2mm, 3mm))?
        .cut(x)
    // the end
}
";

#[test]
fn spaces_and_indents_follow_one_rule() {
    assert_eq!(formatted(UGLY), NEAT);
    assert_eq!(formatted(NEAT), NEAT);
}

#[test]
fn the_models_have_the_usual_look() {
    for name in [
        "starter",
        "nameplate",
        "channel",
        "bassinet",
        "bracket",
        "crank",
        "duct",
        "handle",
        "knob",
        "label",
        "measure",
        "sensorbox",
        "vase",
    ] {
        let path = format!("{}/../../models/{name}.fcad", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).expect("the model is there");
        assert_eq!(formatted(&text), text, "{name}");
    }
}

#[test]
fn a_file_that_cannot_be_read_stays_as_it_is() {
    let problems =
        format(&Source::new("example.fcad", "fn build( {}")).expect_err("the bracket is open");
    assert_eq!(problems[0].code_text(), "unexpected_token");
}

#[test]
fn a_sign_and_a_comparison_have_their_spaces() {
    let lines = "let a = -(1mm)\nlet b = a > (b + c)\nlet c = a > -1mm\nlet d: List<Length> = [-(a), 2 * -(b)]\nlet e = a - (b)\nlet f = [a] > [-b]\n";
    assert_eq!(formatted(lines), lines);
}

#[test]
fn a_semicolon_stays_where_a_minus_would_join_the_line_above() {
    for (text, neat) in [
        (
            "fn f() -> Int { let x = 1; -x }\n",
            "fn f() -> Int { let x = 1;\n    -x }\n",
        ),
        (
            "fn f(n: Int) -> Int { match n { 1 => 10; -1 => 20, _ => 0 } }\n",
            "fn f(n: Int) -> Int { match n { 1 => 10;\n    -1 => 20, _ => 0 } }\n",
        ),
        (
            "fn f() -> Int { dbg(1); // one\n -2;\n }\n",
            "fn f() -> Int { dbg(1); // one\n    -2\n}\n",
        ),
    ] {
        assert_eq!(formatted(text), neat);
        assert_eq!(formatted(neat), neat);
    }
}

#[test]
fn a_name_like_a_type_can_be_compared() {
    let text = "fn f(List: Int, b: List<Int>) -> Bool { List < 5 && b.len() > 2 }\n\nlet a = 1mm\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn a_space_behind_the_dot_of_a_case_changes_once() {
    let written =
        "fn f(x: E) -> Int {\n    match x {\n        . A => 1\n        . B => 2\n    }\n}\n";
    let neat = "fn f(x: E) -> Int {\n    match x {\n        .A => 1\n        .B => 2\n    }\n}\n";
    assert_eq!(formatted(written), neat);
    assert_eq!(formatted(neat), neat);
}

#[test]
fn a_comment_stands_above_the_line_that_it_is_about() {
    let text = "fn f(own: Solid) -> Result<Solid> {
// first
let long =
// one
1mm + // two
// three
2mm
own
// a hole
// for the screw
.cut(own)?
/* and a rim */
.chamfer(
// all of them
edges(),
long
// no more
)?
// the end
}
// behind
";
    let neat = "fn f(own: Solid) -> Result<Solid> {
    // first
    let long =
        // one
        1mm + // two
        // three
        2mm
    own
        // a hole
        // for the screw
        .cut(own)?
        /* and a rim */
        .chamfer(
            // all of them
            edges(),
            long
            // no more
        )?
    // the end
}
// behind
";
    assert_eq!(formatted(text), neat);
    assert_eq!(formatted(neat), neat);
}
#[test]
fn a_unary_sign_stays_attached_after_a_refinement_clause_keyword() {
    let text = "type Count = Int where  - value<0\n\
                type Temp = Number where - 10<value\n\
                fn difference(where: Int) -> Int { where-1 }\n";
    let neat = "type Count = Int where -value < 0\n\
                type Temp = Number where -10 < value\n\
                fn difference(where: Int) -> Int { where - 1 }\n";
    assert_eq!(formatted(text), neat);
    assert_eq!(formatted(neat), neat);
}

#[test]
fn an_unindented_type_local_can_precede_a_constructor_on_the_next_line() {
    let text = "type Wall = Length where value >= 0.8mm\nfn make(type: Int) -> Wall {\ntype\nWall(1mm)\n}\n";
    let neat = "type Wall = Length where value >= 0.8mm\nfn make(type: Int) -> Wall {\n    type\n    Wall(1mm)\n}\n";
    assert_eq!(formatted(text), neat);
}

#[test]
fn signs_stay_with_test_bounds_but_names_can_still_be_operands() {
    let model = crate::model::around(
        "let most = width
let _ = most-1mm",
    );
    let text = format!(
        r#"{model}
test "bounds" {{
    holds
    low x of design at most - 5mm
    low x of design between - 10mm and - 5mm
    high x of design at least + 5mm
}}
"#
    );
    let neat = formatted(&text);
    assert!(neat.contains("let _ = most - 1mm"));
    assert!(neat.contains("low x of design at most -5mm"));
    assert!(neat.contains("low x of design between -10mm and -5mm"));
    assert!(neat.contains("high x of design at least +5mm"));
    assert_eq!(formatted(&neat), neat);
}
