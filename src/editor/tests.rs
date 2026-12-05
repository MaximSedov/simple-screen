use super::*;

#[test]
fn inline_caption_uses_image_coordinates_and_empty_drafts_leave_history_intact() {
    let editor = Editor::new();
    let bitmap = Bitmap::new(1280, 960).unwrap();
    let view = editor.view(&bitmap);
    let click = Point::new(view.x + view.w / 3, view.y + view.h / 2);
    let expected = view.image_edge(click, bitmap.w, bitmap.h);
    editor.install(bitmap);
    editor.select_tool(Tool::Text);
    editor.down(click).unwrap();
    editor.draft.replace("Привет, Max!".to_owned());
    assert!(editor.doc.borrow().as_ref().unwrap().objects.is_empty());

    editor.down(Point::new(click.x + 25, click.y + 10)).unwrap();
    editor.draft.replace("discard me".to_owned());
    editor.cancel_caption();
    editor.down(click).unwrap();
    editor.finish_caption().unwrap();
    {
        let doc = editor.doc.borrow();
        let objects = &doc.as_ref().unwrap().objects;
        assert!(
            matches!(objects.as_slice(), [Annotation::Text { at, value, .. }]
            if *at == expected && value == "Привет, Max!")
        );
    }
    editor.undo();
    assert!(editor.doc.borrow().as_ref().unwrap().objects.is_empty());
}

#[test]
fn drag_preview_delivers_a_complete_frame_without_modifying_the_document() {
    let editor = Editor::new();
    editor.install(Bitmap::new(280, 160).unwrap());
    let original = editor.preview_bytes().unwrap();
    let view = editor.view(&editor.doc.borrow().as_ref().unwrap().original);
    editor.down(Point::new(view.x + 12, view.y + 15)).unwrap();
    editor.motion(Point::new(view.x + 100, view.y + 55));
    let preview = editor.preview_bytes().unwrap();
    assert_eq!(preview.len(), 54 + 280 * 160 * 4);
    assert_eq!(&preview[..2], b"BM");
    assert_ne!(original, preview);
    editor.cancel_drag();
    assert_eq!(original, editor.preview_bytes().unwrap());
}

#[test]
fn move_tool_repositions_every_annotation_and_export_uses_new_coordinates() {
    let editor = Editor::new();
    for tool in [Tool::Arrow, Tool::Text, Tool::Blur, Tool::RoundedRect] {
        let mut bitmap = Bitmap::new(280, 160).unwrap();
        for (i, p) in bitmap
            .bytes_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let shade = if (i + i / 280) % 2 == 0 { 35 } else { 220 };
            *p = [shade, shade, shade, 255];
        }
        let original = bitmap.bytes().to_vec();
        let view = editor.view(&bitmap);
        let point = |x, y| Point::new(view.x + x, view.y + y);
        editor.install(bitmap);
        let select = |t| editor.select_tool(t);
        select(tool);
        editor.down(point(20, 25)).unwrap();
        if tool == Tool::Text {
            editor.draft.replace("Тест".to_owned());
            editor.finish_caption().unwrap();
        }
        editor.up(point(90, 65)).unwrap();
        let snapshot = || {
            let mut out = Vec::new();
            editor
                .doc
                .borrow()
                .as_ref()
                .unwrap()
                .export(|image| {
                    out = image.bytes().to_vec();
                    Ok(())
                })
                .unwrap();
            out
        };
        let before = snapshot();
        assert_ne!(before, original);
        let original_object = editor.doc.borrow().as_ref().unwrap().objects[0].clone();
        select(Tool::Move);
        let grab_y = if tool == Tool::RoundedRect {
            let at = |x: usize, y: usize| (y * 280 + x) * 4;
            for (x, y) in [(20, 25), (48, 41)] {
                let i = at(x, y);
                assert_eq!(&before[i..i + 4], &original[i..i + 4]);
            }
            let i = at(48, 26);
            let [r, g, b] = COLORS[editor.color.get()].1;
            assert_eq!(&before[i..i + 3], &[b, g, r]);
            assert!(!original_object.hit(Point::new(48, 41), 5.0));
            26
        } else {
            41
        };
        editor.down(point(48, grab_y)).unwrap();
        editor.motion(point(168, grab_y + 35));
        editor.up(point(168, grab_y + 35)).unwrap();
        assert_eq!(
            editor.doc.borrow().as_ref().unwrap().objects[0],
            original_object.moved(Point::new(120, 35), 280, 160)
        );
        let after = snapshot();
        assert_ne!(before, after);
        for y in 0..160 {
            let start = y * 280 * 4;
            let end = start + 120 * 4;
            assert_eq!(
                after[start..end],
                original[start..end],
                "old location must be restored"
            );
        }
        editor.undo();
        assert_eq!(before, snapshot());
    }
}
