// SPDX-License-Identifier: GPL-3.0-or-later
//! Binary MSTS shape-file reader. The token layout and record traversal follow
//! Open Rails ShapeFile.cs; unsupported rendering metadata is skipped safely.

#![forbid(unsafe_code)]

use openrails_sbr::{SbrFile, SbrPayload};
use std::error::Error;
use std::fmt;

const MAX_RECORDS: usize = 1_000_000;
const SHAPE: u32 = 71;
const SHAPE_HEADER: u32 = 70;
const VOLUMES: u32 = 68;
const VOL_SPHERE: u32 = 69;
const SHADER_NAMES: u32 = 72;
const NAMED_SHADER: u32 = 129;
const TEXTURE_FILTER_NAMES: u32 = 74;
const NAMED_FILTER_MODE: u32 = 125;
const COLOURS: u32 = 11;
const COLOUR: u32 = 10;
const LIGHT_MATERIALS: u32 = 18;
const LIGHT_MATERIAL: u32 = 17;
const POINTS: u32 = 7;
const POINT: u32 = 2;
const UV_POINTS: u32 = 9;
const UV_POINT: u32 = 8;
const NORMALS: u32 = 5;
const VECTOR: u32 = 3;
const MATRICES: u32 = 66;
const MATRIX: u32 = 65;
const IMAGES: u32 = 14;
const IMAGE: u32 = 13;
const TEXTURES: u32 = 16;
const TEXTURE: u32 = 15;
const LOD_CONTROLS: u32 = 31;
const LOD_CONTROL: u32 = 32;
const DISTANCE_LEVELS_HEADER: u32 = 33;
const DISTANCE_LEVEL_HEADER: u32 = 34;
const DLEVEL_SELECTION: u32 = 35;
const HIERARCHY: u32 = 67;
const DISTANCE_LEVELS: u32 = 36;
const DISTANCE_LEVEL: u32 = 37;
const SUB_OBJECTS: u32 = 38;
const SUB_OBJECT: u32 = 39;
const VERTICES: u32 = 50;
const VERTEX: u32 = 48;
const VERTEX_UVS: u32 = 49;
const VERTEX_SETS: u32 = 52;
const VERTEX_SET: u32 = 51;
const PRIMITIVES: u32 = 53;
const PRIM_STATE_IDX: u32 = 56;
const INDEXED_TRILIST: u32 = 60;
const VERTEX_IDXS: u32 = 63;
const VTX_STATES: u32 = 47;
const VTX_STATE: u32 = 46;
const PRIM_STATES: u32 = 55;
const PRIM_STATE: u32 = 54;
const TEX_IDXS: u32 = 61;
const NORMAL_IDXS: u32 = 6;
const FLAGS: u32 = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShapeError {
    pub file_name: String,
    pub byte_offset: usize,
    pub message: String,
}
impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:byte {}: {}",
            self.file_name, self.byte_offset, self.message
        )
    }
}
impl Error for ShapeError {}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeFile {
    pub header: Option<ShapeHeader>,
    pub volumes: Vec<ShapeVolume>,
    pub shader_names: Vec<String>,
    pub texture_filter_names: Vec<String>,
    pub colors: Vec<ShapeColor>,
    pub light_materials: Vec<ShapeLightMaterial>,
    pub points: Vec<[f32; 3]>,
    pub uv_points: Vec<[f32; 2]>,
    pub normals: Vec<[f32; 3]>,
    pub matrices: Vec<ShapeMatrix>,
    pub images: Vec<String>,
    pub textures: Vec<ShapeTexture>,
    pub vertex_states: Vec<ShapeVertexState>,
    pub primitive_states: Vec<ShapePrimitiveState>,
    pub lod_controls: Vec<LodControl>,
    pub warnings: Vec<ShapeWarning>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShapeWarning {
    pub message: String,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShapeHeader {
    pub flags1: u32,
    pub flags2: Option<u32>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeVolume {
    pub center: [f32; 3],
    pub radius: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeColor {
    pub alpha: f32,
    pub red: f32,
    pub green: f32,
    pub blue: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeLightMaterial {
    pub flags: u32,
    pub diffuse_color_index: i32,
    pub ambient_color_index: i32,
    pub specular_color_index: i32,
    pub emissive_color_index: i32,
    pub specular_power: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeMatrix {
    pub name: Option<String>,
    pub rows: [[f32; 3]; 4],
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeTexture {
    pub image_index: i32,
    pub filter_mode: i32,
    pub mip_map_lod_bias: f32,
    pub border_color: u32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShapeVertexState {
    pub flags: u32,
    pub matrix_index: i32,
    pub light_material_index: i32,
    pub light_config_index: i32,
    pub light_flags: u32,
    pub matrix2: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapePrimitiveState {
    pub name: Option<String>,
    pub flags: u32,
    pub shader_index: i32,
    pub texture_indices: Vec<i32>,
    pub z_bias: f32,
    pub vertex_state_index: i32,
    pub alpha_test_mode: i32,
    pub light_config_index: i32,
    pub z_buffer_mode: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LodControl {
    pub distance_levels: Vec<DistanceLevel>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DistanceLevel {
    pub selection_distance: f32,
    pub hierarchy: Vec<i32>,
    pub sub_objects: Vec<ShapeSubObject>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeSubObject {
    pub vertices: Vec<ShapeVertex>,
    pub vertex_sets: Vec<VertexSet>,
    pub primitives: Vec<ShapePrimitive>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeVertex {
    pub flags: u32,
    pub point_index: i32,
    pub normal_index: i32,
    pub color1: u32,
    pub color2: u32,
    pub uv_indices: Vec<i32>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VertexSet {
    pub vertex_state_index: i32,
    pub start_vertex: i32,
    pub vertex_count: i32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Triangle {
    pub a: i32,
    pub b: i32,
    pub c: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapePrimitive {
    pub primitive_state_index: i32,
    pub triangles: Vec<Triangle>,
}

impl ShapeFile {
    pub fn parse(
        bytes: impl Into<Vec<u8>>,
        file_name: impl Into<String>,
    ) -> Result<Self, ShapeError> {
        Self::parse_shared(std::sync::Arc::from(bytes.into()), file_name)
    }

    pub fn parse_shared(
        bytes: std::sync::Arc<[u8]>,
        file_name: impl Into<String>,
    ) -> Result<Self, ShapeError> {
        let file_name = file_name.into();
        let file =
            SbrFile::open_shared(bytes, file_name.clone()).map_err(|e| from_sbr(&file_name, e))?;
        let SbrPayload::Binary(mut root) = file.payload else {
            return Err(error(
                &file_name,
                0,
                "shape file has text content; expected SIMISA binary",
            ));
        };
        let mut shape_block = root.read_sub_block().map_err(|e| from_sbr(&file_name, e))?;
        expect(&file_name, &shape_block, SHAPE, "shape")?;
        let mut shape = Self {
            header: None,
            volumes: Vec::new(),
            shader_names: Vec::new(),
            texture_filter_names: Vec::new(),
            colors: Vec::new(),
            light_materials: Vec::new(),
            points: Vec::new(),
            uv_points: Vec::new(),
            normals: Vec::new(),
            matrices: Vec::new(),
            images: Vec::new(),
            textures: Vec::new(),
            vertex_states: Vec::new(),
            primitive_states: Vec::new(),
            lod_controls: Vec::new(),
            warnings: Vec::new(),
        };
        while !shape_block.end_of_block() {
            let mut block = shape_block
                .read_sub_block()
                .map_err(|e| from_sbr(&file_name, e))?;
            match block.id().unwrap_or(u32::MAX) {
                SHAPE_HEADER => shape.header = Some(read_shape_header(&file_name, &mut block)?),
                VOLUMES => shape.volumes = read_volumes(&file_name, &mut block)?,
                SHADER_NAMES => {
                    shape.shader_names =
                        read_names(&file_name, &mut block, SHADER_NAMES, NAMED_SHADER)?
                }
                TEXTURE_FILTER_NAMES => {
                    shape.texture_filter_names = read_names(
                        &file_name,
                        &mut block,
                        TEXTURE_FILTER_NAMES,
                        NAMED_FILTER_MODE,
                    )?
                }
                COLOURS => shape.colors = read_colors(&file_name, &mut block)?,
                LIGHT_MATERIALS => {
                    shape.light_materials = read_light_materials(&file_name, &mut block)?
                }
                POINTS => shape.points = read_vec3_list(&file_name, &mut block, POINTS, POINT)?,
                UV_POINTS => {
                    shape.uv_points = read_vec2_list(&file_name, &mut block, UV_POINTS, UV_POINT)?
                }
                NORMALS => shape.normals = read_vec3_list(&file_name, &mut block, NORMALS, VECTOR)?,
                MATRICES => shape.matrices = read_matrices(&file_name, &mut block)?,
                IMAGES => shape.images = read_images(&file_name, &mut block)?,
                TEXTURES => shape.textures = read_textures(&file_name, &mut block)?,
                VTX_STATES => shape.vertex_states = read_vertex_states(&file_name, &mut block)?,
                PRIM_STATES => {
                    shape.primitive_states = read_primitive_states(&file_name, &mut block)?
                }
                LOD_CONTROLS => shape.lod_controls = read_lod_controls(&file_name, &mut block)?,
                _ => {
                    block.skip();
                }
            }
        }
        shape_block.verify_end_of_block();
        root.verify_end_of_block();
        shape.warnings = shape.validate_indices();
        Ok(shape)
    }

    /// Validate references without rejecting the file. Open Rails keeps loading
    /// the shape and reports invalid references as diagnostics.
    pub fn validate_indices(&self) -> Vec<ShapeWarning> {
        let mut warnings = Vec::new();
        for (index, state) in self.vertex_states.iter().enumerate() {
            if state.matrix_index < -1
                || (state.matrix_index >= 0 && state.matrix_index as usize >= self.matrices.len())
            {
                warnings.push(ShapeWarning {
                    message: format!(
                        "Vertex state {index} references matrix {} out of range",
                        state.matrix_index
                    ),
                });
            }
            if state.matrix2 < -1
                || (state.matrix2 >= 0 && state.matrix2 as usize >= self.matrices.len())
            {
                warnings.push(ShapeWarning {
                    message: format!(
                        "Vertex state {index} references secondary matrix {} out of range",
                        state.matrix2
                    ),
                });
            }
            if state.light_material_index >= 0
                && state.light_material_index as usize >= self.light_materials.len()
            {
                warnings.push(ShapeWarning {
                    message: format!(
                        "Vertex state {index} references light material {} out of range",
                        state.light_material_index
                    ),
                });
            }
        }
        for (index, state) in self.primitive_states.iter().enumerate() {
            if state.vertex_state_index < 0
                || state.vertex_state_index as usize >= self.vertex_states.len()
            {
                warnings.push(ShapeWarning {
                    message: format!(
                        "Primitive state {index} references vertex state {} out of range",
                        state.vertex_state_index
                    ),
                });
            }
            if state.shader_index < 0 || state.shader_index as usize >= self.shader_names.len() {
                warnings.push(ShapeWarning {
                    message: format!(
                        "Primitive state {index} references shader {} out of range",
                        state.shader_index
                    ),
                });
            }
            for texture_index in &state.texture_indices {
                if *texture_index < 0 || *texture_index as usize >= self.textures.len() {
                    warnings.push(ShapeWarning {
                        message: format!(
                            "Primitive state {index} references texture {texture_index} out of range"
                        ),
                    });
                }
            }
        }
        for (lod_i, lod) in self.lod_controls.iter().enumerate() {
            for (level_i, level) in lod.distance_levels.iter().enumerate() {
                for (sub_i, sub) in level.sub_objects.iter().enumerate() {
                    for (set_i, vertex_set) in sub.vertex_sets.iter().enumerate() {
                        let end = vertex_set
                            .start_vertex
                            .saturating_add(vertex_set.vertex_count);
                        if vertex_set.vertex_state_index < 0
                            || vertex_set.vertex_state_index as usize >= self.vertex_states.len()
                        {
                            warnings.push(ShapeWarning {
                                message: format!(
                                    "LOD {lod_i}, level {level_i}, sub-object {sub_i}, vertex set {set_i}: vertex state {} out of range",
                                    vertex_set.vertex_state_index
                                ),
                            });
                        }
                        if vertex_set.start_vertex < 0
                            || vertex_set.vertex_count < 0
                            || end as usize > sub.vertices.len()
                        {
                            warnings.push(ShapeWarning {
                                message: format!(
                                    "LOD {lod_i}, level {level_i}, sub-object {sub_i}, vertex set {set_i}: vertex range is invalid"
                                ),
                            });
                        }
                    }
                    for (v_i, vertex) in sub.vertices.iter().enumerate() {
                        if vertex.point_index < 0
                            || vertex.point_index as usize >= self.points.len()
                        {
                            warnings.push(ShapeWarning {
                                message: format!(
                                    "LOD {lod_i}, level {level_i}, sub-object {sub_i}, vertex {v_i}: point index {} out of range",
                                    vertex.point_index
                                ),
                            });
                        }
                        if vertex.normal_index < 0
                            || vertex.normal_index as usize >= self.normals.len()
                        {
                            warnings.push(ShapeWarning {
                                message: format!(
                                    "LOD {lod_i}, level {level_i}, sub-object {sub_i}, vertex {v_i}: normal index {} out of range",
                                    vertex.normal_index
                                ),
                            });
                        }
                        if let Some(&uv) = vertex.uv_indices.first()
                            && (uv < 0 || uv as usize >= self.uv_points.len())
                        {
                            warnings.push(ShapeWarning {
                                message: format!(
                                    "LOD {lod_i}, level {level_i}, sub-object {sub_i}, vertex {v_i}: UV index {uv} out of range"
                                ),
                            });
                        }
                    }
                    for (p_i, primitive) in sub.primitives.iter().enumerate() {
                        if primitive.primitive_state_index < 0
                            || primitive.primitive_state_index as usize
                                >= self.primitive_states.len()
                        {
                            warnings.push(ShapeWarning {
                                message: format!(
                                    "LOD {lod_i}, level {level_i}, sub-object {sub_i}, primitive {p_i}: primitive state {} out of range",
                                    primitive.primitive_state_index
                                ),
                            });
                        }
                        for tri in &primitive.triangles {
                            for idx in [tri.a, tri.b, tri.c] {
                                if idx < 0 || idx as usize >= sub.vertices.len() {
                                    warnings.push(ShapeWarning {
                                        message: format!(
                                            "LOD {lod_i}, level {level_i}, sub-object {sub_i}, primitive {p_i}: vertex index {idx} out of range"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        warnings
    }
}

fn read_count(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<usize, ShapeError> {
    let offset = block.position();
    let n = block.read_i32().map_err(|e| from_sbr(file, e))?;
    if n < 0 || n as usize > MAX_RECORDS {
        return Err(error(
            file,
            offset,
            format!("invalid record count {n}; maximum is {MAX_RECORDS}"),
        ));
    }
    Ok(n as usize)
}
fn expect(
    file: &str,
    block: &openrails_sbr::BinaryBlockReader,
    id: u32,
    name: &str,
) -> Result<(), ShapeError> {
    if block.id() != Some(id) {
        return Err(error(
            file,
            block.position(),
            format!("expected {name} token {id}, got {:?}", block.id()),
        ));
    }
    Ok(())
}
fn finish(block: &mut openrails_sbr::BinaryBlockReader) {
    block.verify_end_of_block();
}
fn read_shape_header(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<ShapeHeader, ShapeError> {
    expect(file, block, SHAPE_HEADER, "shape header")?;
    let flags1 = block.read_flags().map_err(|e| from_sbr(file, e))?;
    let flags2 = if block.end_of_block() {
        None
    } else {
        Some(block.read_flags().map_err(|e| from_sbr(file, e))?)
    };
    finish(block);
    Ok(ShapeHeader { flags1, flags2 })
}

fn read_names(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
    parent_id: u32,
    child_id: u32,
) -> Result<Vec<String>, ShapeError> {
    expect(file, block, parent_id, "shape names")?;
    let count = read_count(file, block)?;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let mut name = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &name, child_id, "named shape entry")?;
        names.push(name.read_string().map_err(|e| from_sbr(file, e))?);
        finish(&mut name);
    }
    finish(block);
    Ok(names)
}

fn read_volumes(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapeVolume>, ShapeError> {
    expect(file, block, VOLUMES, "shape volumes")?;
    let count = read_count(file, block)?;
    let mut volumes = Vec::with_capacity(count);
    for _ in 0..count {
        let mut volume = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &volume, VOL_SPHERE, "bounding sphere")?;
        let mut center = volume.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &center, VECTOR, "bounding sphere center")?;
        let position = center.read_vector3().map_err(|e| from_sbr(file, e))?;
        finish(&mut center);
        let radius = volume.read_f32().map_err(|e| from_sbr(file, e))?;
        finish(&mut volume);
        volumes.push(ShapeVolume {
            center: position,
            radius,
        });
    }
    finish(block);
    Ok(volumes)
}

fn read_colors(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapeColor>, ShapeError> {
    expect(file, block, COLOURS, "shape colors")?;
    let count = read_count(file, block)?;
    let mut colors = Vec::with_capacity(count);
    for _ in 0..count {
        let mut color = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &color, COLOUR, "shape color")?;
        colors.push(ShapeColor {
            alpha: color.read_f32().map_err(|e| from_sbr(file, e))?,
            red: color.read_f32().map_err(|e| from_sbr(file, e))?,
            green: color.read_f32().map_err(|e| from_sbr(file, e))?,
            blue: color.read_f32().map_err(|e| from_sbr(file, e))?,
        });
        finish(&mut color);
    }
    finish(block);
    Ok(colors)
}

fn read_light_materials(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapeLightMaterial>, ShapeError> {
    expect(file, block, LIGHT_MATERIALS, "light materials")?;
    let count = read_count(file, block)?;
    let mut materials = Vec::with_capacity(count);
    for _ in 0..count {
        let mut material = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &material, LIGHT_MATERIAL, "light material")?;
        materials.push(ShapeLightMaterial {
            flags: material.read_flags().map_err(|e| from_sbr(file, e))?,
            diffuse_color_index: material.read_i32().map_err(|e| from_sbr(file, e))?,
            ambient_color_index: material.read_i32().map_err(|e| from_sbr(file, e))?,
            specular_color_index: material.read_i32().map_err(|e| from_sbr(file, e))?,
            emissive_color_index: material.read_i32().map_err(|e| from_sbr(file, e))?,
            specular_power: material.read_f32().map_err(|e| from_sbr(file, e))?,
        });
        finish(&mut material);
    }
    finish(block);
    Ok(materials)
}

fn read_vec3_list(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
    parent: u32,
    child: u32,
) -> Result<Vec<[f32; 3]>, ShapeError> {
    expect(file, block, parent, "vector list")?;
    let count = read_count(file, block)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut item = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &item, child, "3D point")?;
        out.push(item.read_vector3().map_err(|e| from_sbr(file, e))?);
        finish(&mut item);
    }
    finish(block);
    Ok(out)
}
fn read_vec2_list(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
    parent: u32,
    child: u32,
) -> Result<Vec<[f32; 2]>, ShapeError> {
    expect(file, block, parent, "UV list")?;
    let count = read_count(file, block)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut item = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &item, child, "UV point")?;
        out.push([
            item.read_f32().map_err(|e| from_sbr(file, e))?,
            item.read_f32().map_err(|e| from_sbr(file, e))?,
        ]);
        finish(&mut item);
    }
    finish(block);
    Ok(out)
}
fn read_matrices(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapeMatrix>, ShapeError> {
    expect(file, block, MATRICES, "matrices")?;
    let n = read_count(file, block)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &b, MATRIX, "matrix")?;
        let name = b.label().map(str::to_owned);
        let mut rows = [[0.0; 3]; 4];
        for row in &mut rows {
            for v in row {
                *v = b.read_f32().map_err(|e| from_sbr(file, e))?;
            }
        }
        finish(&mut b);
        out.push(ShapeMatrix { name, rows });
    }
    finish(block);
    Ok(out)
}
fn read_images(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<String>, ShapeError> {
    expect(file, block, IMAGES, "images")?;
    let n = read_count(file, block)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &b, IMAGE, "image")?;
        out.push(b.read_string().map_err(|e| from_sbr(file, e))?);
        finish(&mut b);
    }
    finish(block);
    Ok(out)
}
fn read_textures(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapeTexture>, ShapeError> {
    expect(file, block, TEXTURES, "textures")?;
    let n = read_count(file, block)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut b = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &b, TEXTURE, "texture")?;
        let image_index = b.read_i32().map_err(|e| from_sbr(file, e))?;
        let filter_mode = b.read_i32().map_err(|e| from_sbr(file, e))?;
        let mip_map_lod_bias = b.read_f32().map_err(|e| from_sbr(file, e))?;
        let border_color = if b.end_of_block() {
            0xff000000
        } else {
            b.read_flags().map_err(|e| from_sbr(file, e))?
        };
        finish(&mut b);
        out.push(ShapeTexture {
            image_index,
            filter_mode,
            mip_map_lod_bias,
            border_color,
        });
    }
    finish(block);
    Ok(out)
}
fn read_vertex_states(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapeVertexState>, ShapeError> {
    expect(file, block, VTX_STATES, "vertex states")?;
    let count = read_count(file, block)?;
    let mut states = Vec::with_capacity(count);
    for _ in 0..count {
        let mut state = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &state, VTX_STATE, "vertex state")?;
        let flags = state.read_flags().map_err(|e| from_sbr(file, e))?;
        let matrix_index = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let light_material_index = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let light_config_index = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let light_flags = state.read_flags().map_err(|e| from_sbr(file, e))?;
        let matrix2 = if state.end_of_block() {
            -1
        } else {
            state.read_i32().map_err(|e| from_sbr(file, e))?
        };
        finish(&mut state);
        states.push(ShapeVertexState {
            flags,
            matrix_index,
            light_material_index,
            light_config_index,
            light_flags,
            matrix2,
        });
    }
    finish(block);
    Ok(states)
}

fn read_primitive_states(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<ShapePrimitiveState>, ShapeError> {
    expect(file, block, PRIM_STATES, "primitive states")?;
    let count = read_count(file, block)?;
    let mut states = Vec::with_capacity(count);
    for _ in 0..count {
        let mut state = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &state, PRIM_STATE, "primitive state")?;
        let name = state.label().map(str::to_owned);
        let flags = state.read_flags().map_err(|e| from_sbr(file, e))?;
        let shader_index = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let mut texture_block = state.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &texture_block, TEX_IDXS, "primitive texture indices")?;
        let texture_count = read_count(file, &mut texture_block)?;
        let mut texture_indices = Vec::with_capacity(texture_count);
        for _ in 0..texture_count {
            texture_indices.push(texture_block.read_i32().map_err(|e| from_sbr(file, e))?);
        }
        finish(&mut texture_block);
        let z_bias = state.read_f32().map_err(|e| from_sbr(file, e))?;
        let vertex_state_index = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let alpha_test_mode = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let light_config_index = state.read_i32().map_err(|e| from_sbr(file, e))?;
        let z_buffer_mode = state.read_i32().map_err(|e| from_sbr(file, e))?;
        finish(&mut state);
        states.push(ShapePrimitiveState {
            name,
            flags,
            shader_index,
            texture_indices,
            z_bias,
            vertex_state_index,
            alpha_test_mode,
            light_config_index,
            z_buffer_mode,
        });
    }
    finish(block);
    Ok(states)
}

fn read_lod_controls(
    file: &str,
    block: &mut openrails_sbr::BinaryBlockReader,
) -> Result<Vec<LodControl>, ShapeError> {
    expect(file, block, LOD_CONTROLS, "LOD controls")?;
    let n = read_count(file, block)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut lod = block.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &lod, LOD_CONTROL, "LOD control")?;
        let mut header = lod.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(
            file,
            &header,
            DISTANCE_LEVELS_HEADER,
            "distance levels header",
        )?;
        finish(&mut header);
        let mut levels = lod.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &levels, DISTANCE_LEVELS, "distance levels")?;
        let mut distance_levels = Vec::new();
        let m = read_count(file, &mut levels)?;
        for _ in 0..m {
            distance_levels.push(read_distance_level(file, &mut levels)?);
        }
        finish(&mut levels);
        finish(&mut lod);
        out.push(LodControl { distance_levels });
    }
    finish(block);
    Ok(out)
}
fn read_distance_level(
    file: &str,
    parent: &mut openrails_sbr::BinaryBlockReader,
) -> Result<DistanceLevel, ShapeError> {
    let mut level = parent.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &level, DISTANCE_LEVEL, "distance level")?;
    let mut header = level.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(
        file,
        &header,
        DISTANCE_LEVEL_HEADER,
        "distance level header",
    )?;
    let mut selection = header.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &selection, DLEVEL_SELECTION, "LOD selection")?;
    let selection_distance = selection.read_f32().map_err(|e| from_sbr(file, e))?;
    finish(&mut selection);
    let mut hierarchy_block = header.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &hierarchy_block, HIERARCHY, "hierarchy")?;
    let hn = read_count(file, &mut hierarchy_block)?;
    let mut hierarchy = Vec::with_capacity(hn);
    for _ in 0..hn {
        hierarchy.push(hierarchy_block.read_i32().map_err(|e| from_sbr(file, e))?);
    }
    finish(&mut hierarchy_block);
    finish(&mut header);
    let mut subs = level.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &subs, SUB_OBJECTS, "sub-objects")?;
    let sn = read_count(file, &mut subs)?;
    let mut sub_objects = Vec::with_capacity(sn);
    for _ in 0..sn {
        sub_objects.push(read_sub_object(file, &mut subs)?);
    }
    finish(&mut subs);
    finish(&mut level);
    Ok(DistanceLevel {
        selection_distance,
        hierarchy,
        sub_objects,
    })
}
fn read_sub_object(
    file: &str,
    parent: &mut openrails_sbr::BinaryBlockReader,
) -> Result<ShapeSubObject, ShapeError> {
    let mut b = parent.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &b, SUB_OBJECT, "sub-object")?;
    let mut header = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
    header.skip();
    let mut vb = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &vb, VERTICES, "vertices")?;
    let n = read_count(file, &mut vb)?;
    let mut vertices = Vec::with_capacity(n);
    for _ in 0..n {
        let mut v = vb.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &v, VERTEX, "vertex")?;
        let flags = v.read_flags().map_err(|e| from_sbr(file, e))?;
        let point_index = v.read_i32().map_err(|e| from_sbr(file, e))?;
        let normal_index = v.read_i32().map_err(|e| from_sbr(file, e))?;
        let color1 = v.read_flags().map_err(|e| from_sbr(file, e))?;
        let color2 = v.read_flags().map_err(|e| from_sbr(file, e))?;
        let mut uv = v.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &uv, VERTEX_UVS, "vertex UV indices")?;
        let un = read_count(file, &mut uv)?;
        let mut uv_indices = Vec::with_capacity(un);
        for _ in 0..un {
            uv_indices.push(uv.read_i32().map_err(|e| from_sbr(file, e))?);
        }
        finish(&mut uv);
        finish(&mut v);
        vertices.push(ShapeVertex {
            flags,
            point_index,
            normal_index,
            color1,
            color2,
            uv_indices,
        });
    }
    finish(&mut vb);
    let mut vs = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &vs, VERTEX_SETS, "vertex sets")?;
    let vn = read_count(file, &mut vs)?;
    let mut vertex_sets = Vec::with_capacity(vn);
    for _ in 0..vn {
        let mut v = vs.read_sub_block().map_err(|e| from_sbr(file, e))?;
        expect(file, &v, VERTEX_SET, "vertex set")?;
        vertex_sets.push(VertexSet {
            vertex_state_index: v.read_i32().map_err(|e| from_sbr(file, e))?,
            start_vertex: v.read_i32().map_err(|e| from_sbr(file, e))?,
            vertex_count: v.read_i32().map_err(|e| from_sbr(file, e))?,
        });
        finish(&mut v);
    }
    finish(&mut vs);
    let mut ps = b.read_sub_block().map_err(|e| from_sbr(file, e))?;
    expect(file, &ps, PRIMITIVES, "primitives")?;
    let pn = read_count(file, &mut ps)?;
    let mut primitives = Vec::new();
    let mut state = 0;
    for _ in 0..pn {
        let mut p = ps.read_sub_block().map_err(|e| from_sbr(file, e))?;
        match p.id() {
            Some(PRIM_STATE_IDX) => {
                state = p.read_i32().map_err(|e| from_sbr(file, e))?;
                finish(&mut p);
            }
            Some(INDEXED_TRILIST) => {
                let mut idx = p.read_sub_block().map_err(|e| from_sbr(file, e))?;
                expect(file, &idx, VERTEX_IDXS, "vertex indices")?;
                let raw = read_count(file, &mut idx)?;
                if raw % 3 != 0 {
                    return Err(error(
                        file,
                        idx.position(),
                        format!("triangle index count {raw} is not divisible by 3"),
                    ));
                }
                let mut triangles = Vec::with_capacity(raw / 3);
                for _ in 0..raw / 3 {
                    triangles.push(Triangle {
                        a: idx.read_i32().map_err(|e| from_sbr(file, e))?,
                        b: idx.read_i32().map_err(|e| from_sbr(file, e))?,
                        c: idx.read_i32().map_err(|e| from_sbr(file, e))?,
                    });
                }
                finish(&mut idx);
                let mut ni = p.read_sub_block().map_err(|e| from_sbr(file, e))?;
                expect(file, &ni, NORMAL_IDXS, "normal indices")?;
                let nn = read_count(file, &mut ni)?;
                for _ in 0..nn {
                    let _ = ni.read_i32().map_err(|e| from_sbr(file, e))?;
                    let _ = ni.read_i32().map_err(|e| from_sbr(file, e))?;
                }
                finish(&mut ni);
                let mut fl = p.read_sub_block().map_err(|e| from_sbr(file, e))?;
                expect(file, &fl, FLAGS, "primitive flags")?;
                let fnn = read_count(file, &mut fl)?;
                for _ in 0..fnn {
                    let _ = fl.read_flags().map_err(|e| from_sbr(file, e))?;
                }
                finish(&mut fl);
                finish(&mut p);
                primitives.push(ShapePrimitive {
                    primitive_state_index: state,
                    triangles,
                });
            }
            other => {
                return Err(error(
                    file,
                    p.position(),
                    format!("unexpected primitive token {other:?}"),
                ));
            }
        }
    }
    finish(&mut ps);
    finish(&mut b);
    Ok(ShapeSubObject {
        vertices,
        vertex_sets,
        primitives,
    })
}
fn error(file: &str, offset: usize, message: impl Into<String>) -> ShapeError {
    ShapeError {
        file_name: file.to_owned(),
        byte_offset: offset,
        message: message.into(),
    }
}
fn from_sbr(file: &str, e: openrails_sbr::SbrError) -> ShapeError {
    error(file, e.byte_offset, e.message)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(id: u16, label: &str, payload: &[u8]) -> Vec<u8> {
        let units: Vec<u16> = label.encode_utf16().collect();
        let mut out = Vec::new();
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(
            &(1u32 + units.len() as u32 * 2 + payload.len() as u32).to_le_bytes(),
        );
        out.push(units.len() as u8);
        for u in units {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(payload);
        out
    }
    fn count_payload(n: i32, items: Vec<Vec<u8>>) -> Vec<u8> {
        let mut p = n.to_le_bytes().to_vec();
        for i in items {
            p.extend(i);
        }
        p
    }
    fn header() -> Vec<u8> {
        let mut h = b"SIMISA@@@@@@@@@@".to_vec();
        let mut sh = [0u8; 16];
        sh[..8].copy_from_slice(b"JINX0b1b");
        h.extend(sh);
        h
    }
    #[test]
    fn parses_shape_header_shader_names_and_bounding_volume() {
        let mut header_payload = 0x12_u32.to_le_bytes().to_vec();
        header_payload.extend(0x34_u32.to_le_bytes());
        let shape_header = block(SHAPE_HEADER as u16, "", &header_payload);
        let shader_name = block(NAMED_SHADER as u16, "", &{
            let units: Vec<u16> = "TexDiff".encode_utf16().collect();
            let mut payload = (units.len() as u16).to_le_bytes().to_vec();
            for unit in units {
                payload.extend(unit.to_le_bytes());
            }
            payload
        });
        let shader_names = block(
            SHADER_NAMES as u16,
            "",
            &count_payload(1, vec![shader_name]),
        );
        let filter_name = block(NAMED_FILTER_MODE as u16, "", &{
            let units: Vec<u16> = "MipLinear".encode_utf16().collect();
            let mut payload = (units.len() as u16).to_le_bytes().to_vec();
            for unit in units {
                payload.extend(unit.to_le_bytes());
            }
            payload
        });
        let filters = block(
            TEXTURE_FILTER_NAMES as u16,
            "",
            &count_payload(1, vec![filter_name]),
        );
        let center = block(
            VECTOR as u16,
            "",
            &[1.0_f32, 2.0, 3.0]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
        );
        let mut sphere_payload = center;
        sphere_payload.extend(4.0_f32.to_le_bytes());
        let sphere = block(VOL_SPHERE as u16, "", &sphere_payload);
        let volumes = block(VOLUMES as u16, "", &count_payload(1, vec![sphere]));

        let mut payload = shape_header;
        payload.extend(volumes);
        payload.extend(shader_names);
        payload.extend(filters);
        let mut bytes = header();
        bytes.extend(block(SHAPE as u16, "", &payload));
        let shape = ShapeFile::parse(bytes, "metadata.s").unwrap();
        assert_eq!(shape.header.as_ref().unwrap().flags1, 0x12);
        assert_eq!(shape.header.as_ref().unwrap().flags2, Some(0x34));
        assert_eq!(shape.shader_names, ["TexDiff"]);
        assert_eq!(shape.texture_filter_names, ["MipLinear"]);
        assert_eq!(shape.volumes[0].center, [1.0, 2.0, 3.0]);
        assert_eq!(shape.volumes[0].radius, 4.0);
    }

    #[test]
    fn parses_vertex_and_primitive_render_states() {
        let mut vertex_state_payload = Vec::new();
        vertex_state_payload.extend(0_u32.to_le_bytes());
        vertex_state_payload.extend(0_i32.to_le_bytes());
        vertex_state_payload.extend((-5_i32).to_le_bytes());
        vertex_state_payload.extend(0_i32.to_le_bytes());
        vertex_state_payload.extend(2_u32.to_le_bytes());
        let vertex_state = block(VTX_STATE as u16, "", &vertex_state_payload);
        let vertex_states = block(VTX_STATES as u16, "", &count_payload(1, vec![vertex_state]));

        let mut primitive_state_payload = Vec::new();
        primitive_state_payload.extend(0_u32.to_le_bytes());
        primitive_state_payload.extend(2_i32.to_le_bytes());
        primitive_state_payload.extend(block(
            TEX_IDXS as u16,
            "",
            &count_payload(1, vec![0_i32.to_le_bytes().to_vec()]),
        ));
        primitive_state_payload.extend(0.25_f32.to_le_bytes());
        primitive_state_payload.extend(0_i32.to_le_bytes());
        primitive_state_payload.extend(1_i32.to_le_bytes());
        primitive_state_payload.extend(0_i32.to_le_bytes());
        primitive_state_payload.extend(1_i32.to_le_bytes());
        let primitive_state = block(PRIM_STATE as u16, "body", &primitive_state_payload);
        let primitive_states = block(
            PRIM_STATES as u16,
            "",
            &count_payload(1, vec![primitive_state]),
        );

        let mut payload = vertex_states;
        payload.extend(primitive_states);
        let mut bytes = header();
        bytes.extend(block(SHAPE as u16, "", &payload));
        let shape = ShapeFile::parse(bytes, "states.s").unwrap();
        assert_eq!(shape.vertex_states[0].light_material_index, -5);
        assert_eq!(shape.vertex_states[0].light_flags, 2);
        assert_eq!(shape.primitive_states[0].name.as_deref(), Some("body"));
        assert_eq!(shape.primitive_states[0].shader_index, 2);
        assert_eq!(shape.primitive_states[0].texture_indices, [0]);
        assert_eq!(shape.primitive_states[0].z_bias, 0.25);
    }

    #[test]
    fn reads_shape_points_uvs_and_normals() {
        let mut p = Vec::new();
        for v in [1.0f32, 2.0, 3.0] {
            p.extend(v.to_le_bytes());
        }
        let pts = block(
            POINTS as u16,
            "",
            &count_payload(1, vec![block(POINT as u16, "", &p)]),
        );
        let mut uv = Vec::new();
        uv.extend(0.25f32.to_le_bytes());
        uv.extend(0.75f32.to_le_bytes());
        let uvs = block(
            UV_POINTS as u16,
            "",
            &count_payload(1, vec![block(UV_POINT as u16, "", &uv)]),
        );
        let mut no = Vec::new();
        for v in [0.0f32, 1.0, 0.0] {
            no.extend(v.to_le_bytes());
        }
        let norms = block(
            NORMALS as u16,
            "",
            &count_payload(1, vec![block(VECTOR as u16, "", &no)]),
        );
        let mut payload = pts;
        payload.extend(uvs);
        payload.extend(norms);
        let mut bytes = header();
        bytes.extend(block(SHAPE as u16, "", &payload));
        let shape = ShapeFile::parse(bytes, "fixture.s").unwrap();
        assert_eq!(shape.points, vec![[1.0, 2.0, 3.0]]);
        assert_eq!(shape.uv_points, vec![[0.25, 0.75]]);
        assert_eq!(shape.normals, vec![[0.0, 1.0, 0.0]]);
    }
    #[test]
    fn rejects_unreasonable_counts() {
        let pts = block(POINTS as u16, "", &(-1i32).to_le_bytes());
        let mut bytes = header();
        bytes.extend(block(SHAPE as u16, "", &pts));
        let e = ShapeFile::parse(bytes, "bad.s").unwrap_err();
        assert!(e.message.contains("invalid record count"));
    }
    #[test]
    fn extracts_real_triangle_topology_from_nested_shape_blocks() {
        fn ints(values: &[i32]) -> Vec<u8> {
            values.iter().flat_map(|v| v.to_le_bytes()).collect()
        }
        fn floats(values: &[f32]) -> Vec<u8> {
            values.iter().flat_map(|v| v.to_le_bytes()).collect()
        }
        fn vertex(point: i32) -> Vec<u8> {
            let mut payload = Vec::new();
            payload.extend(0_u32.to_le_bytes());
            payload.extend(point.to_le_bytes());
            payload.extend(0_i32.to_le_bytes());
            payload.extend(0xffff_ffff_u32.to_le_bytes());
            payload.extend(0xff00_0000_u32.to_le_bytes());
            payload.extend(block(
                VERTEX_UVS as u16,
                "",
                &count_payload(1, vec![ints(&[0])]),
            ));
            block(VERTEX as u16, "", &payload)
        }

        let points = block(
            POINTS as u16,
            "",
            &count_payload(
                3,
                vec![
                    block(POINT as u16, "", &floats(&[0.0, 0.0, 0.0])),
                    block(POINT as u16, "", &floats(&[1.0, 0.0, 0.0])),
                    block(POINT as u16, "", &floats(&[0.0, 1.0, 0.0])),
                ],
            ),
        );
        let uv = block(
            UV_POINTS as u16,
            "",
            &count_payload(1, vec![block(UV_POINT as u16, "", &floats(&[0.0, 0.0]))]),
        );
        let normal = block(
            NORMALS as u16,
            "",
            &count_payload(1, vec![block(VECTOR as u16, "", &floats(&[0.0, 0.0, 1.0]))]),
        );

        // ShapeFile.cs consumes the sub-object header as a structured child.
        // This reader currently skips its metadata while retaining mesh payload.
        let sub_header = block(40, "", &[]);
        let vertices = block(
            VERTICES as u16,
            "",
            &count_payload(3, vec![vertex(0), vertex(1), vertex(2)]),
        );
        let vertex_sets = block(VERTEX_SETS as u16, "", &count_payload(0, vec![]));
        let vertex_indices = block(VERTEX_IDXS as u16, "", &{
            let mut data = 3_i32.to_le_bytes().to_vec();
            data.extend(ints(&[0, 1, 2]));
            data
        });
        let normal_indices = block(NORMAL_IDXS as u16, "", &count_payload(0, vec![]));
        let primitive_flags = block(FLAGS as u16, "", &count_payload(0, vec![]));
        let mut triangle_payload = vertex_indices;
        triangle_payload.extend(normal_indices);
        triangle_payload.extend(primitive_flags);
        let triangle_list = block(INDEXED_TRILIST as u16, "", &triangle_payload);
        let state = block(PRIM_STATE_IDX as u16, "", &ints(&[0]));
        let primitives = block(
            PRIMITIVES as u16,
            "",
            &count_payload(2, vec![state, triangle_list]),
        );

        let mut sub_payload = sub_header;
        sub_payload.extend(vertices);
        sub_payload.extend(vertex_sets);
        sub_payload.extend(primitives);
        let sub_object = block(SUB_OBJECT as u16, "", &sub_payload);
        let sub_objects = block(SUB_OBJECTS as u16, "", &count_payload(1, vec![sub_object]));

        let selection = block(DLEVEL_SELECTION as u16, "", &floats(&[1000.0]));
        let hierarchy = block(HIERARCHY as u16, "", &count_payload(0, vec![]));
        let mut level_header_payload = selection;
        level_header_payload.extend(hierarchy);
        let level_header = block(DISTANCE_LEVEL_HEADER as u16, "", &level_header_payload);
        let mut level_payload = level_header;
        level_payload.extend(sub_objects);
        let distance_level = block(DISTANCE_LEVEL as u16, "", &level_payload);
        let levels = block(
            DISTANCE_LEVELS as u16,
            "",
            &count_payload(1, vec![distance_level]),
        );
        let levels_header = block(DISTANCE_LEVELS_HEADER as u16, "", &ints(&[0]));
        let mut lod_payload = levels_header;
        lod_payload.extend(levels);
        let lod = block(LOD_CONTROL as u16, "", &lod_payload);
        let lods = block(LOD_CONTROLS as u16, "", &count_payload(1, vec![lod]));

        let mut shape_payload = points;
        shape_payload.extend(uv);
        shape_payload.extend(normal);
        shape_payload.extend(lods);
        let mut bytes = header();
        bytes.extend(block(SHAPE as u16, "", &shape_payload));

        let parsed = ShapeFile::parse(bytes, "triangle.s").unwrap();
        let level = &parsed.lod_controls[0].distance_levels[0];
        assert_eq!(level.sub_objects[0].vertices.len(), 3);
        assert_eq!(
            level.sub_objects[0].primitives[0].triangles,
            [Triangle { a: 0, b: 1, c: 2 }]
        );
        assert_eq!(level.selection_distance, 1000.0);
    }

    #[test]
    fn rejects_invalid_mesh_indices() {
        let shape = ShapeFile {
            header: None,
            volumes: vec![],
            shader_names: vec![],
            texture_filter_names: vec![],
            colors: vec![],
            light_materials: vec![],
            points: vec![],
            uv_points: vec![],
            normals: vec![],
            matrices: vec![],
            images: vec![],
            textures: vec![],
            vertex_states: vec![],
            primitive_states: vec![],
            lod_controls: vec![LodControl {
                distance_levels: vec![DistanceLevel {
                    selection_distance: 0.0,
                    hierarchy: vec![],
                    sub_objects: vec![ShapeSubObject {
                        vertices: vec![ShapeVertex {
                            flags: 0,
                            point_index: 4,
                            normal_index: 0,
                            color1: 0,
                            color2: 0,
                            uv_indices: vec![],
                        }],
                        vertex_sets: vec![],
                        primitives: vec![],
                    }],
                }],
            }],
            warnings: Vec::new(),
        };
        assert!(
            shape
                .validate_indices()
                .iter()
                .any(|warning| warning.message.contains("point index"))
        );
    }
}
