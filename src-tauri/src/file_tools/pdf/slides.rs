use super::{render, Job, Result, IO};
use crate::file_tools::{archive, Format};
use std::fs;
use std::path::Path;

const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const PACKAGE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const BASE: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const SHAPE_GROUP: &str =
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
const COLOR_MAP: &str = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;

fn write(dir: &Path, name: &str, body: &str) -> Result<()> {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().ok_or(IO)?).map_err(|_| IO)?;
    fs::write(path, format!("{HEADER}{body}")).map_err(|_| IO)
}

fn rels(dir: &Path, name: &str, links: &[(&str, &str, &str)]) -> Result<()> {
    let items = links
        .iter()
        .map(|(id, kind, target)| {
            format!(r#"<Relationship Id="{id}" Type="{OFFICE_REL}/{kind}" Target="{target}"/>"#)
        })
        .collect::<String>();
    write(
        dir,
        name,
        &format!(r#"<Relationships xmlns="{PACKAGE_REL}">{items}</Relationships>"#),
    )
}

fn theme() -> String {
    let colors = [
        ("dk1", "000000"),
        ("lt1", "FFFFFF"),
        ("dk2", "202020"),
        ("lt2", "E4E7EB"),
        ("accent1", "4176AC"),
        ("accent2", "C65911"),
        ("accent3", "56823C"),
        ("accent4", "82519D"),
        ("accent5", "448F9A"),
        ("accent6", "CB9635"),
        ("hlink", "0563C1"),
        ("folHlink", "954F72"),
    ]
    .iter()
    .map(|(name, rgb)| format!(r#"<a:{name}><a:srgbClr val="{rgb}"/></a:{name}>"#))
    .collect::<String>();
    let font = r#"<a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let line = format!(r#"<a:ln w="9525">{fill}<a:prstDash val="solid"/></a:ln>"#);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        r#"<a:theme xmlns:a="{A}" name="Drop Panels"><a:themeElements>
        <a:clrScheme name="Drop Panels">{colors}</a:clrScheme>
        <a:fontScheme name="Arial"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme>
        <a:fmtScheme name="Drop Panels"><a:fillStyleLst>{fill_list}</a:fillStyleLst>
        <a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst>
        <a:bgFillStyleLst>{fill_list}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
        fill_list = fill.repeat(3),
        lines = line.repeat(3)
    )
}

pub fn presentation(
    source: &Path,
    scratch: &Path,
    output: &Path,
    dpi: u16,
    job: &Job<'_>,
) -> Result<()> {
    let dir = scratch.join("slides");
    fs::create_dir_all(dir.join("ppt/media")).map_err(|_| IO)?;
    let mut pages = Vec::new();
    render(source, dpi, job, |index, bytes, width, height| {
        fs::write(dir.join(format!("ppt/media/page{index}.jpg")), bytes).map_err(|_| IO)?;
        pages.push((width, height));
        Ok(())
    })?;
    let (w, h) = pages[0];
    let slide_w = (w * 12700.0).round().clamp(914400.0, 51206400.0) as usize;
    let slide_h = (h * 12700.0).round().clamp(914400.0, 51206400.0) as usize;

    let mut links = vec![(
        "rId1".to_string(),
        "slideMaster",
        "slideMasters/slideMaster1.xml".to_string(),
    )];
    let mut ids = String::new();
    let mut types = String::new();
    for (i, (w, h)) in pages.into_iter().enumerate() {
        job.check()?;
        let page = i + 1;
        let id = i + 256;
        let link = i + 2;
        ids.push_str(&format!(r#"<p:sldId id="{id}" r:id="rId{link}"/>"#));
        links.push((
            format!("rId{link}"),
            "slide",
            format!("slides/slide{page}.xml"),
        ));
        types.push_str(&format!(
            r#"<Override PartName="/ppt/slides/slide{page}.xml" ContentType="{BASE}.slide+xml"/>"#
        ));
        let scale = (slide_w as f64 / w).min(slide_h as f64 / h);
        let (cx, cy) = ((w * scale).round() as usize, (h * scale).round() as usize);
        let (x, y) = ((slide_w - cx) / 2, (slide_h - cy) / 2);
        write(
            &dir,
            &format!("ppt/slides/slide{page}.xml"),
            &format!(
                r#"
<p:sld xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{OFFICE_REL}"><p:cSld><p:spTree>{SHAPE_GROUP}
<p:pic><p:nvPicPr><p:cNvPr id="2" name="{page}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>
<p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
</p:pic></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
            ),
        )?;
        rels(
            &dir,
            &format!("ppt/slides/_rels/slide{page}.xml.rels"),
            &[
                ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("rId2", "image", &format!("../media/page{page}.jpg")),
            ],
        )?;
    }
    write(
        &dir,
        "ppt/presentation.xml",
        &format!(
            r#"
<p:presentation xmlns:p="{P}" xmlns:r="{OFFICE_REL}">
<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
<p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{slide_w}" cy="{slide_h}"/><p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>"#
        ),
    )?;
    rels(
        &dir,
        "ppt/_rels/presentation.xml.rels",
        &links
            .iter()
            .map(|(id, kind, path)| (id.as_str(), *kind, path.as_str()))
            .collect::<Vec<_>>(),
    )?;
    write(
        &dir,
        "ppt/slideMasters/slideMaster1.xml",
        &format!(
            r#"
<p:sldMaster xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{OFFICE_REL}">
<p:cSld><p:spTree>{SHAPE_GROUP}</p:spTree></p:cSld>{COLOR_MAP}
<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
<p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#
        ),
    )?;
    rels(
        &dir,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &[
            ("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
            ("rId2", "theme", "../theme/theme1.xml"),
        ],
    )?;
    write(
        &dir,
        "ppt/slideLayouts/slideLayout1.xml",
        &format!(
            r#"
<p:sldLayout xmlns:p="{P}" xmlns:a="{A}" type="blank" preserve="1">
<p:cSld><p:spTree>{SHAPE_GROUP}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"#
        ),
    )?;
    rels(
        &dir,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")],
    )?;
    write(&dir, "ppt/theme/theme1.xml", &theme())?;
    rels(
        &dir,
        "_rels/.rels",
        &[("rId1", "officeDocument", "ppt/presentation.xml")],
    )?;
    write(
        &dir,
        "[Content_Types].xml",
        &format!(
            r#"
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/><Default Extension="jpg" ContentType="image/jpeg"/>
<Override PartName="/ppt/presentation.xml" ContentType="{BASE}.presentation.main+xml"/>
<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="{BASE}.slideMaster+xml"/>
<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="{BASE}.slideLayout+xml"/>
<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>{types}</Types>"#
        ),
    )?;
    archive::pack(
        &dir,
        output,
        Format::Zip,
        &["[Content_Types].xml", "_rels", "ppt"],
        job,
    )
}
