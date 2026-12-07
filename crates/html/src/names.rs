//! Names of elements and attributes beyond the static atom tables, and the case adjustments
//! the HTML standard applies to SVG and MathML names.

use crate::node::Namespace;

/// SVG element names whose canonical form is not lowercase.
const SVG_TAGS: [&str; 37] = [
    "altGlyph",
    "altGlyphDef",
    "altGlyphItem",
    "animateColor",
    "animateMotion",
    "animateTransform",
    "clipPath",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "foreignObject",
    "glyphRef",
    "linearGradient",
    "radialGradient",
    "textPath",
];

/// SVG attribute names whose canonical form is not lowercase.
const SVG_ATTRIBUTES: [&str; 58] = [
    "attributeName",
    "attributeType",
    "baseFrequency",
    "baseProfile",
    "calcMode",
    "clipPathUnits",
    "diffuseConstant",
    "edgeMode",
    "filterUnits",
    "glyphRef",
    "gradientTransform",
    "gradientUnits",
    "kernelMatrix",
    "kernelUnitLength",
    "keyPoints",
    "keySplines",
    "keyTimes",
    "lengthAdjust",
    "limitingConeAngle",
    "markerHeight",
    "markerUnits",
    "markerWidth",
    "maskContentUnits",
    "maskUnits",
    "numOctaves",
    "pathLength",
    "patternContentUnits",
    "patternTransform",
    "patternUnits",
    "pointsAtX",
    "pointsAtY",
    "pointsAtZ",
    "preserveAlpha",
    "preserveAspectRatio",
    "primitiveUnits",
    "refX",
    "refY",
    "repeatCount",
    "repeatDur",
    "requiredExtensions",
    "requiredFeatures",
    "specularConstant",
    "specularExponent",
    "spreadMethod",
    "startOffset",
    "stdDeviation",
    "stitchTiles",
    "surfaceScale",
    "systemLanguage",
    "tableValues",
    "targetX",
    "targetY",
    "textLength",
    "viewBox",
    "viewTarget",
    "xChannelSelector",
    "yChannelSelector",
    "zoomAndPan",
];

/// Lowercased names, one per dynamic atom, in a single buffer.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    text: String,
    ends: Vec<u32>,
}

impl Names {
    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.ends.clear();
    }

    /// Appends a name as the tokenizer would emit it: ASCII lowercased, NUL replaced.
    pub(crate) fn push(&mut self, name: &str) {
        for character in name.chars() {
            self.text.push(match character {
                '\0' => '\u{fffd}',
                _ => character.to_ascii_lowercase(),
            });
        }
        self.ends.push(self.text.len() as u32);
    }

    pub(crate) fn len(&self) -> usize {
        self.ends.len()
    }

    pub(crate) fn get(&self, index: usize) -> &str {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.ends[previous] as usize);
        &self.text[start..self.ends[index] as usize]
    }
}

/// Returns the canonical name of an element in `namespace`, given its lowercase name.
pub(crate) fn element(namespace: Namespace, name: &str) -> Option<&'static str> {
    (namespace == Namespace::Svg)
        .then(|| {
            SVG_TAGS
                .iter()
                .find(|tag| tag.eq_ignore_ascii_case(name))
                .copied()
        })
        .flatten()
}

/// Returns the qualified name of an attribute on an element in `namespace`, given its
/// lowercase name.
pub(crate) fn attribute(namespace: Namespace, name: &str) -> Option<&'static str> {
    match namespace {
        Namespace::Html => None,
        Namespace::MathMl if name == "definitionurl" => Some("definitionURL"),
        Namespace::Svg => SVG_ATTRIBUTES
            .iter()
            .find(|attribute| attribute.eq_ignore_ascii_case(name))
            .copied(),
        Namespace::MathMl => None,
    }
}

/// Splits a foreign attribute into its namespace prefix and local name, as `xlink:href`.
pub fn attribute_namespace(name: &str) -> Option<(&'static str, &str)> {
    match name {
        "xlink:actuate" | "xlink:arcrole" | "xlink:href" | "xlink:role" | "xlink:show"
        | "xlink:title" | "xlink:type" => Some(("xlink", &name[6..])),
        "xml:lang" | "xml:space" => Some(("xml", &name[4..])),
        "xmlns" => Some(("xmlns", name)),
        "xmlns:xlink" => Some(("xmlns", &name[6..])),
        _ => None,
    }
}
