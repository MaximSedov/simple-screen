use super::*;
use std::ptr::{null, null_mut};
use winapi::um::wingdi::*;

#[test]
fn inline_caption_uses_image_coordinates_and_empty_drafts_leave_history_intact() {
    nwg::init().unwrap();
    let editor = Editor::new().unwrap();
    let bitmap = Bitmap::new(1280, 960).unwrap();
    let view = editor.view(&bitmap);
    let click = Point::new(view.x + view.w / 3, view.y + view.h / 2);
    let expected = view.image_edge(click, bitmap.w, bitmap.h);
    editor.install(bitmap);
    editor.select_tool(Tool::Text);
    editor.down(click).unwrap();
    editor.caption.input.set_text("Привет, Max!");
    assert!(editor.doc.borrow().as_ref().unwrap().objects.is_empty());

    editor.down(Point::new(click.x + 25, click.y + 10)).unwrap();
    editor.caption.input.set_text("discard me");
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
fn drag_frame_reaches_window_in_one_blit() {
    nwg::init().unwrap();
    let editor = Editor::new().unwrap();
    let image = Bitmap::new(280, 160).unwrap();
    let view = editor.view(&image);
    editor.install(image);
    editor.down(Point::new(view.x + 12, view.y + 15)).unwrap();
    editor.motion(Point::new(view.x + 100, view.y + 55));
    // Record precisely what the paint handler sends to the destination DC.
    let bytes = unsafe {
        let dc = CreateEnhMetaFileW(null_mut(), null(), null(), null());
        assert!(!dc.is_null());
        editor.paint(dc);
        let file = CloseEnhMetaFile(dc);
        let size = GetEnhMetaFileBits(file, 0, null_mut());
        let mut bytes = vec![0; size as usize];
        GetEnhMetaFileBits(file, size, bytes.as_mut_ptr());
        DeleteEnhMetaFile(file);
        bytes
    };
    let mut draws = Vec::new();
    let mut pos = 0;
    while pos + 8 <= bytes.len() {
        let typ = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        assert!(size >= 8);
        if matches!(
            typ,
            EMR_BITBLT
                | EMR_STRETCHBLT
                | EMR_STRETCHDIBITS
                | EMR_RECTANGLE
                | EMR_EXTTEXTOUTW
                | EMR_LINETO
                | EMR_FILLRGN
                | EMR_ROUNDRECT
        ) {
            draws.push(typ);
        }
        pos += size;
    }
    assert!(
        matches!(
            draws.as_slice(),
            [EMR_BITBLT | EMR_STRETCHBLT | EMR_STRETCHDIBITS]
        ),
        "intermediate drawing operations on the window: {draws:?}"
    );
}

#[test]
fn move_tool_repositions_every_annotation_and_export_uses_new_coordinates() {
    nwg::init().unwrap();
    let editor = Editor::new().unwrap();
    for tool in [Tool::Arrow, Tool::Text, Tool::Blur] {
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
            editor.caption.input.set_text("Тест");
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
        editor.down(point(48, 41)).unwrap();
        editor.motion(point(168, 76));
        editor.up(point(168, 76)).unwrap();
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
