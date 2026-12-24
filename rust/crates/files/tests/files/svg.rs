use std::f64::consts::PI;

use bloodcad_files::{
    ImportError, ImportErrorKind, ScaleSource, Svg, SvgScale, SvgShape, read_svg, read_svg_path,
};
use bloodcad_kernel::{Chain, Loop, ShapeErrorKind, Tolerance, V2, extrude, trig, v2};

use super::support::{assert_near, on_line};

fn closed(c: &Chain) -> &Loop {
    match c {
        Chain::Closed(l) => l,
        Chain::Open(_) => panic!("the ends meet"),
    }
}

fn path_area(d: &str) -> f64 {
    let chains = read_svg_path(d, 1.0).unwrap();
    chains.iter().map(|c| closed(c).area()).sum()
}

fn page(body: &str, head: &str) -> Result<Svg, ImportError> {
    let text = format!(
        "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" {head}>\n{body}\n</svg>"
    );
    read_svg(text.as_bytes(), SvgScale::FromFile)
}

fn svg(body: &str) -> Svg {
    page(body, "").unwrap()
}

fn refused(body: &str) -> ImportError {
    page(body, "").unwrap_err()
}

fn raw(text: &str) -> Result<Svg, ImportError> {
    read_svg(text.as_bytes(), SvgScale::FromFile)
}

/// The area of a shape that is one piece
fn area(s: &SvgShape) -> f64 {
    let d = s.drawing().unwrap();
    assert_eq!(d.profiles().len(), 1);
    d.area()
}

fn first_place(s: &Svg) -> V2 {
    closed(&s.shapes[0].chains[0]).curves()[0].from_point()
}

#[test]
fn every_path_command_draws_its_curve_with_y_turned_up() {
    // clockwise on the screen is clockwise with y up as well, since the page turns over once
    assert_eq!(path_area("M0 0L10 0L10 10L0 10Z"), -100.0);
    assert_eq!(path_area("m0 0h10v10h-10z"), -100.0);
    let two = "M 0,0 10,0 10,10 0,10 z m 20 0 h 2 v 2 h -2 z";
    assert_eq!(path_area(two), -104.0);
    let large = read_svg_path("M0 0H10V-5H0Z", 2.0).unwrap();
    assert_eq!(closed(&large[0]).curves()[1].to_point(), v2(20.0, 10.0));
    // a parabola over a chord of 12 with its control point 6 off covers two thirds of the triangle
    assert_near(path_area("M0 0Q6 6 12 0Z"), 24.0, 1e-9);
    assert_near(path_area("M0 0Q6 6 12 0T24 0Z"), 0.0, 1e-9);
    assert_near(path_area("M0 0q3 3 6 0t6 0t6 0Z"), 6.0, 1e-9);
    // a hump of a cubic has 0.6 times the area of its hull with straight sides
    assert_near(path_area("M0 0C0 6 12 6 12 0Z"), 0.6 * 12.0 * 6.0, 1e-9);
    assert_near(path_area("M0 0C0 6 12 6 12 0S24 -6 24 0Z"), 0.0, 1e-9);
    // the smooth forms have nothing to continue after a line
    assert_near(
        path_area("M0 0H0S0 6 12 0Z"),
        path_area("M0 0C0 0 0 6 12 0Z"),
        1e-12,
    );
    assert_near(path_area("M0 0H12T0 6Z"), -36.0, 1e-9);
}

#[test]
fn arcs_choose_the_side_and_size_that_their_flags_ask_for() {
    // from (0, 0) to (6, 0) with radius 5: a small part of 0.6435 rad each side of the middle
    let small = 25.0 * trig::asin(0.6) - 12.0;
    let large = 25.0 * PI - small;
    for (d, wanted) in [
        // on the page, positive turns clockwise and bulges up here, so y up sees it above the
        // chord
        ("M0 0A5 5 0 0 1 6 0Z", -small),
        ("M0 0A5 5 0 0 0 6 0Z", small),
        ("M0 0A5 5 0 1 1 6 0Z", -large),
        ("M0 0a5 5 0 106 0Z", large),
        // radii that are too short grow to half a circle over the distance
        ("M0 0A1 1 0 0 1 6 0Z", -4.5 * PI),
        // half an ellipse turned by a quarter
        ("M0 0A2 3 90 0 1 6 0Z", -3.0 * PI),
    ] {
        assert_near(path_area(d), wanted, 1e-9);
    }
    // an arc without a radius is a straight line, and one to its own start is no arc
    assert_eq!(path_area("M0 0A0 5 0 0 1 6 0V6Z"), -18.0);
    assert_eq!(path_area("M0 0A5 5 0 1 1 0 0H6V6Z"), -18.0);
}

#[test]
fn damaged_paths_are_refused() {
    use ImportErrorKind::{BadNumber, BadSyntax, Empty, Shape, TooMany};
    for (d, kind) in [
        ("L 5 5", BadSyntax),
        ("M 0 0 L 5", BadNumber),
        ("M 0 0 L 5 1e999", BadNumber),
        ("M 0 0 A 5 5 0 2 1 6 0", BadNumber),
        ("M 0 0 B 5 5", BadSyntax),
        ("M 0 0 L 5 5 # 3", BadSyntax),
        ("", Empty),
        ("M 3 3", Empty),
        ("M 0 0 L 2e6 0", Shape(ShapeErrorKind::OutOfReach.into())),
    ] {
        assert_eq!(read_svg_path(d, 1.0).unwrap_err(), kind.into(), "{d}");
    }
    let many = format!("M0 0{}", "h1v1".repeat(100_001));
    let most = 200_000;
    let found = read_svg_path(&many, 1.0).unwrap_err();
    assert_eq!(found, TooMany { most }.into());
    // also when no chain has too many
    let closed = format!("M0 0{}", "h1v1z".repeat(100_001));
    let found = read_svg_path(&closed, 1.0).unwrap_err();
    assert_eq!(found, TooMany { most }.into());
}

#[test]
fn basic_shapes_groups_and_transforms_land_in_place() {
    let s = svg("<g transform=\"translate(10 20) scale(2)\">\
         <rect id=\"plate\" width=\"8\" height=\"4\" rx=\"1\"/>\
         <g transform=\"rotate(90 1,1)\"><circle cx=\"2\" cy=\"1\" r=\".5\"/></g></g>\
         <ellipse cx=\"-9\" rx=\"3\" ry=\"2\"/><polygon points=\"50,0 54,0 54,3\"/><line x2=\"5\"/>");
    assert_eq!((s.shapes.len(), s.skipped.len()), (5, 0));
    assert_eq!(s.shapes[0].id, "plate");
    let areas: Vec<f64> = s.shapes[..4].iter().map(area).collect();
    for (found, wanted) in areas.iter().zip([4.0 * (28.0 + PI), PI, 6.0 * PI, 6.0]) {
        assert_near(*found, wanted, 1e-9);
    }
    // the circle turns from (2, 1) to (1, 2), then goes to (12, 24) on the page
    let b = s.shapes[1].drawing().unwrap().bounds();
    let center = (b.low() + b.high()) * 0.5;
    assert_near((center - v2(12.0, -24.0)).len(), 0.0, 1e-9);
    assert!(matches!(s.shapes[4].chains[..], [Chain::Open(_)]));
    let open = s.shapes[4].drawing().unwrap_err();
    assert_eq!(open, ImportErrorKind::OpenOutline.into());
}

#[test]
fn every_transform_moves_a_point() {
    // from (1, 2), with y down
    for (transform, x, y) in [
        ("matrix(1 2 3 4 5 6)", 12.0, 16.0),
        ("translate(3)", 4.0, 2.0),
        ("translate(3, 4)", 4.0, 6.0),
        ("scale(3)", 3.0, 6.0),
        ("scale(3 4)", 3.0, 8.0),
        ("rotate(90)", -2.0, 1.0),
        ("rotate(90 , 1 1)", 0.0, 1.0),
        ("skewX(45)", 3.0, 2.0),
        ("skewY(45)", 1.0, 3.0),
        ("translate(1) , scale(2)", 3.0, 4.0),
        ("scale(2) translate(1)", 4.0, 4.0),
        ("none", 1.0, 2.0),
        ("", 1.0, 2.0),
    ] {
        let body = format!("<polygon transform=\"{transform}\" points=\"1,2 9,2 9,8\"/>");
        let at = first_place(&svg(&body));
        assert_near((at - v2(x, -y)).len(), 0.0, 1e-9);
    }
    for bad in [
        "spin(3)",
        "scale",
        "scale(1",
        "scale(1 2 3)",
        "matrix(1 2 3 4 5 6 7)",
        "skewX(90)",
        "none scale(2)",
    ] {
        let body = format!("<circle r=\"3\" transform=\"{bad}\"/>");
        assert_eq!(
            refused(&body),
            on_line(ImportErrorKind::BadSyntax, 3),
            "{bad}"
        );
    }
}

#[test]
fn fill_rules_and_separate_shapes_make_holes() {
    let rings = "M0 0H10V10H0Z M2 2H8V8H2Z";
    // both squares run the same way
    let s = svg(&format!(
        "<path d=\"{rings}\"/><path fill-rule=\"nonzero\" style=\"fill:red; fill-rule: evenodd\" \
         transform=\"translate(20)\" d=\"{rings}\"/>"
    ));
    assert_near(area(&s.shapes[0]), 100.0, 1e-12);
    assert_near(area(&s.shapes[1]), 64.0, 1e-12);
    let plan = svg("<circle r=\"9\"/><circle r=\"4\"/>").drawing().unwrap();
    assert_near(plan.area(), 65.0 * PI, 1e-9);
    let sheet = extrude(&plan.profiles()[0], 0.4, Tolerance::STANDARD).unwrap();
    assert_near(sheet.volume(), 26.0 * PI, 0.3);
    let meets = svg("<circle r=\"9\"/><circle r=\"4\" cx=\"6\"/>").drawing();
    assert_eq!(meets.unwrap_err(), ImportErrorKind::OutlinesMeet.into());
}

#[test]
fn the_size_of_the_page_sets_the_scale() {
    let square = "<rect width=\"10\" height=\"10\"/>";
    let side = |s: Svg| (s.drawing().unwrap().area().sqrt(), s.source);
    for (head, wanted, source) in [
        ("", 10.0, ScaleSource::Assumed),
        (
            "width=\"300px\" viewBox=\"0 0 100 100\"",
            10.0,
            ScaleSource::Assumed,
        ),
        ("width=\"100%\" height=\"9em\"", 10.0, ScaleSource::Assumed),
        (
            "width=\"5in\" height=\"5in\" viewBox=\"0 0 100 100\"",
            12.7,
            ScaleSource::File,
        ),
        // the drawing keeps its form and fits the shorter side
        (
            "width=\"40mm\" height=\"20mm\" viewBox=\"0 0 100 100\"",
            2.0,
            ScaleSource::File,
        ),
        ("width=\"96mm\"", 254.0 / 96.0, ScaleSource::File),
        (
            "width=\"72pt\" viewBox=\"0 0 25.4 1\"",
            10.0,
            ScaleSource::File,
        ),
        (
            "height=\"6pc\" viewBox=\"0 0 1 25.4\"",
            10.0,
            ScaleSource::File,
        ),
        (
            "height=\"40Q\" viewBox=\"0 0 1 1\"",
            100.0,
            ScaleSource::File,
        ),
        (
            "height=\"1cm\" viewBox=\"0 0 1 1\"",
            100.0,
            ScaleSource::File,
        ),
    ] {
        let (found, who) = side(page(square, head).unwrap());
        assert_near(found, wanted, 1e-9);
        assert_eq!(who, source, "{head}");
    }
    let inch = svg("<rect width=\"1in\" height=\"25.4mm\"/>");
    assert_near(side(inch).0, 96.0, 1e-9);
    let text = format!("<svg width=\"5in\" viewBox=\"0 0 9 9\">{square}</svg>");
    let fixed = |mm| read_svg(text.as_bytes(), SvgScale::Millimeters(mm));
    let (found, who) = side(fixed(0.5).unwrap());
    assert_near(found, 5.0, 1e-12);
    assert_eq!(who, ScaleSource::Caller);
    let out_of_reach = ImportErrorKind::Shape(ShapeErrorKind::OutOfReach.into());
    for bad in [0.0, -1.0, f64::NAN] {
        assert_eq!(fixed(bad).unwrap_err(), out_of_reach.into());
    }
    let too_large = ImportErrorKind::ScaleTooLarge;
    for bad in [2e6, 1e200, f64::INFINITY] {
        assert_eq!(fixed(bad).unwrap_err(), too_large.into());
    }
    let path = |mm| read_svg_path("M0 0H1V1Z", mm).unwrap_err().kind;
    assert_eq!(path(1e200), too_large);
    // a size below zero would turn the drawing around
    for bad in [0.0, -1.0, f64::NAN] {
        assert_eq!(path(bad), out_of_reach);
    }
    let speck = page(square, "width=\"1mm\" viewBox=\"0 0 1e-200 1e-200\"");
    assert_eq!(speck.unwrap_err(), on_line(too_large, 3));
}

#[test]
fn hidden_content_is_left_out_and_what_the_reader_does_not_know_is_counted() {
    let s = svg(
        "<!-- c --><defs><circle r=\"1\"/></defs><g display=\"none\"><circle r=\"2\"/>\
         <text>a</text></g><circle r=\"3\"/><text>a</text><use href=\"#a\"/><text>b</text>\
         <clipPath><rect width=\"1\" height=\"1\"/></clipPath>",
    );
    assert_near(s.drawing().unwrap().area(), 9.0 * PI, 1e-9);
    // a definition is no hidden shape, and one group hides a circle
    let counts = |s: Svg| -> Vec<String> {
        let all = s.skipped.iter();
        all.map(|(kind, n)| format!("{n} {kind}")).collect()
    };
    assert_eq!(counts(s), ["1 hidden shape", "2 text", "1 use"]);
    let s = svg(
        "<g visibility=\"hidden\"><path d=\"M0 0H1V1Z\"/><text>a</text>\
         <rect width=\"2\" height=\"2\" visibility=\"visible\"/></g>\
         <g style=\"display:none\"><g><line x2=\"1\"/><defs><circle r=\"1\"/></defs></g></g>",
    );
    assert_near(s.drawing().unwrap().area(), 4.0, 1e-9);
    assert_eq!(counts(s), ["2 hidden shape"]);
    // what a clip or a mask cuts off is still there
    let s = svg(
        "<g clip-path=\"url(#a)\"><rect width=\"2\" height=\"2\" style=\"mask: url(#b)\"/></g>\
         <g clip-path=\"none\" mask=\"none\"/>",
    );
    assert_near(s.drawing().unwrap().area(), 4.0, 1e-9);
    assert_eq!(counts(s), ["1 clip-path", "1 mask"]);
}

#[test]
fn damaged_files_are_refused_with_the_line() {
    use ImportErrorKind::{
        BadNumber, BadSyntax, BadUnit, Empty, ScaleTooLarge, Shape, TooDeep, TooMany, Truncated,
        Unsupported,
    };
    let singular = Shape(ShapeErrorKind::Singular.into());
    for (body, kind) in [
        ("<circle r=\"three\"/>", BadNumber),
        ("<circle r=\"-3\"/>", BadNumber),
        ("<rect width=\"-3\" height=\"3\"/>", BadNumber),
        ("<polygon points=\"0 0 3\"/>", BadNumber),
        ("<polygon points=\"0 0 3 0 x\"/>", BadNumber),
        ("<circle r=\"3\" transform=\"scale(0)\"/>", singular),
        (
            "<circle r=\"3\" transform=\"scale(1e200)\"/>",
            ScaleTooLarge,
        ),
        // two that are fine alone go beyond any number together
        (
            "<g transform=\"scale(1e200)\"><circle r=\"3\" transform=\"scale(1e200, 0)\"/></g>",
            ScaleTooLarge,
        ),
        ("<svg x=\"5\"><circle r=\"3\"/></svg>", Unsupported),
        ("<rect width=\"50%\" height=\"3\"/>", Unsupported),
        ("<rect width=\"2em\" height=\"3\"/>", Unsupported),
        ("<rect width=\"2furlong\" height=\"3\"/>", BadUnit),
        ("<circle r=\"3\" r=\"4\"/>", BadSyntax),
        ("<circle r=3/>", BadSyntax),
        // the tag goes on into the next one
        ("<circle r=\"3\"", BadSyntax),
        ("<circle r=\"&three;\"/>", BadSyntax),
        ("<circle r=\"3\" id=\"&three;\"/>", BadSyntax),
        ("<circle r=\"3\" id=\"<g>\"/>", BadSyntax),
        ("<circle r=\"3\"id=\"4\"/>", BadSyntax),
        ("< r=\"3\"/>", BadSyntax),
        ("<circle\"3\"/>", BadSyntax),
        ("<circle r=\"3\" <!--id=\"3\"/>", BadSyntax),
        ("<g>&three;</g>", BadSyntax),
        ("<?<g/> ?>", BadSyntax),
        ("<g>&#0;</g>", BadSyntax),
        ("<g>a ]]> b</g>", BadSyntax),
        ("<g>\u{1}</g>", BadSyntax),
        ("<!-- a -- b -->", BadSyntax),
    ] {
        assert_eq!(refused(body), on_line(kind, 3), "{body}");
    }
    assert_eq!(refused("<g>\n<circle r=\"3\"/>"), on_line(BadSyntax, 5));
    let unit = page("<circle r=\"3\"/>", "width=\"3furlong\"");
    assert_eq!(unit.unwrap_err(), on_line(BadUnit, 2));
    let view = page("", "width=\"3mm\" viewBox=\"0 0 0 1\"");
    assert_eq!(view.unwrap_err(), on_line(BadNumber, 2));
    assert_eq!(refused("<text>only words</text>"), Empty.into());
    let deep = refused(&"<g>".repeat(300));
    assert_eq!(deep, on_line(TooDeep { most: 200 }, 3));
    let wide: String = (0..257).map(|i| format!(" a{i}=\"\"")).collect();
    let wide = refused(&format!("<g{wide}/>"));
    assert_eq!(wide, on_line(TooMany { most: 256 }, 3));
    for (text, wanted) in [
        ("<html/>", on_line(BadSyntax, 1)),
        ("", Empty.into()),
        ("<svg>\n<circle r=\"3\"/>\n", on_line(Truncated, 3)),
        ("<svg>\n<circle r=\"3", on_line(Truncated, 2)),
        ("<svg>\n<!-- ", on_line(Truncated, 2)),
        ("<svg/>\n<svg/>", on_line(BadSyntax, 2)),
        ("words <svg/>", on_line(BadSyntax, 1)),
        ("<svg/>\nwords", on_line(BadSyntax, 1)),
    ] {
        assert_eq!(raw(text).unwrap_err(), wanted, "{text}");
    }
}

#[test]
fn the_outermost_element_hands_down_its_fill_rule_and_can_hide_the_drawing() {
    let ring = "<path d=\"M0 0H10V10H0ZM2 2H8V8H2Z\"/>";
    assert_near(area(&svg(ring).shapes[0]), 100.0, 1e-9);
    for head in ["fill-rule=\"evenodd\"", "style=\"fill-rule: evenodd\""] {
        assert_near(area(&page(ring, head).unwrap().shapes[0]), 64.0, 1e-9);
    }
    let hidden = page(ring, "display=\"none\"").unwrap_err();
    assert_eq!(hidden, ImportErrorKind::Empty.into());
    // browsers turn the whole page around its middle, whose place depends on the window
    let turned = page(ring, "transform=\"scale(2)\"").unwrap_err();
    assert_eq!(turned, on_line(ImportErrorKind::Unsupported, 2));
}

#[test]
fn the_view_box_puts_the_drawing_on_its_page() {
    let square = "<rect x=\"10\" y=\"20\" width=\"10\" height=\"10\"/>";
    // the left upper corner of a page of 100 by 200, or of 200 by 100, is the origin
    for (size, x, y) in [
        ("width=\"100mm\" height=\"100mm\"", 0.0, 0.0),
        ("width=\"100mm\"", 0.0, 0.0),
        ("width=\"100mm\" height=\"200mm\"", 0.0, -50.0),
        ("width=\"200mm\" height=\"100mm\"", 50.0, 0.0),
        (
            "width=\"200mm\" height=\"100mm\" preserveAspectRatio=\"xMinYMid\"",
            0.0,
            0.0,
        ),
        (
            "width=\"200mm\" height=\"100mm\" preserveAspectRatio=\"xMaxYMax meet\"",
            100.0,
            0.0,
        ),
        (
            "width=\"200mm\" height=\"100mm\" preserveAspectRatio=\"none\"",
            0.0,
            0.0,
        ),
        (
            "width=\"100mm\" height=\"200mm\" preserveAspectRatio=\"xMidYMax slice\"",
            -50.0,
            0.0,
        ),
    ] {
        let s = page(square, &format!("{size} viewBox=\"10 20 100 100\"")).unwrap();
        assert_near((first_place(&s) - v2(x, y)).len(), 0.0, 1e-9);
    }
    // without a real size the numbers of the file stay
    let s = page(square, "viewBox=\"10 20 100 100\"").unwrap();
    assert_eq!(first_place(&s), v2(10.0, -20.0));
}

#[test]
fn invisible_shapes_and_the_frames_of_flowing_text_are_not_outlines() {
    let s = svg("<g visibility=\"hidden\"><circle r=\"1\"/>\
         <circle r=\"2\" style=\"visibility:visible\"/></g>\
         <flowRoot><flowRegion><rect width=\"50\" height=\"50\"/></flowRegion></flowRoot>");
    assert_eq!(s.shapes.len(), 1);
    assert_near(s.drawing().unwrap().area(), 4.0 * PI, 1e-9);
    let hidden = ("hidden shape".into(), 1);
    assert_eq!(s.skipped, [hidden, ("flowRoot".into(), 1)]);
    let moved = refused("<g style=\"transform:translate(100px,0)\"><circle r=\"3\"/></g>");
    assert_eq!(moved, on_line(ImportErrorKind::Unsupported, 3));
    let still = svg("<g style=\"transform:none\"><circle r=\"3\"/></g>");
    assert_eq!(still.shapes.len(), 1);
}

#[test]
fn the_last_or_important_rule_of_a_style_attribute_counts() {
    for bad in [
        "rotate:90deg",
        "translate:5px 0",
        "scale:2",
        "transform:scale(2)",
    ] {
        let found = raw(&format!("<svg style=\"{bad}\"><circle r=\"3\"/></svg>"));
        let wanted = on_line(ImportErrorKind::Unsupported, 1);
        assert_eq!(found.unwrap_err(), wanted, "{bad}");
    }
    for hidden in [
        "visibility:hidden !important",
        "display:none!important;display:inline",
        "visibility:visible;visibility:hidden",
    ] {
        let s = svg(&format!(
            "<circle r=\"1\" style=\"{hidden}\"/><circle r=\"2\"/>"
        ));
        assert_near(s.drawing().unwrap().area(), 4.0 * PI, 1e-9);
    }
}

#[test]
fn a_style_sheet_is_counted_as_its_rules_are_not_applied() {
    let one = [("style".into(), 1)];
    let sheet = "<style type=\"text/css\">.a{display:none}</style>";
    for body in [
        format!("{sheet}<circle r=\"1\" class=\"a\"/>"),
        format!("<defs>{sheet}</defs><circle r=\"1\"/>"),
        "<circle r=\"1\"/><style><![CDATA[.a{fill-rule:evenodd}]]></style>".into(),
    ] {
        let s = svg(&body);
        assert_eq!((s.shapes.len(), &s.skipped[..]), (1, &one[..]), "{body}");
    }
    let linked =
        raw("<?xml version=\"1.0\"?><?xml-stylesheet href=\"a.css\"?><svg><circle r=\"1\"/></svg>");
    assert_eq!(linked.unwrap().skipped, one);
    // these say nothing, and a style attribute is read
    let silent = svg("<style/><style> \n</style><style><![CDATA[]]></style>\
         <style><![CDATA[ \n]]></style><style><!-- none --></style><g>a</g>\
         <circle r=\"1\" style=\"fill:red\"/>");
    assert_eq!(silent.skipped, []);
}

#[test]
fn names_may_have_marks_and_other_encodings() {
    let s = svg("<circle id=\" a &amp; b \" r=\"1\"/>");
    assert_eq!(s.shapes[0].id, "a & b");
    let latin = b"\xef\xbb\xbf<svg><circle id=\"f\xfc\xdfe\" r=\"1\"/></svg>";
    let s = read_svg(latin, SvgScale::FromFile).unwrap();
    assert_eq!(s.shapes[0].id, "f\u{fffd}\u{fffd}e");
}

#[test]
fn names_that_the_file_declares_may_stand_where_nothing_reads_them() {
    let drawing = |place: &str| {
        raw(&format!(
            "<!DOCTYPE svg [\n<!ENTITY ns_svg \"http://www.w3.org/2000/svg\">\n]>\n\
             <svg xmlns=\"&ns_svg;\"><circle r=\"2\"{place}/></svg>"
        ))
    };
    assert_eq!(drawing(" class=\"&ns_svg;\"").unwrap().shapes.len(), 1);
    let bad = on_line(ImportErrorKind::BadSyntax, 4);
    assert_eq!(drawing(" id=\"&ns_svg;\"").unwrap_err(), bad);
}
