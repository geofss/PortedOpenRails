use js_sys::{Float32Array, Uint32Array};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext, WebGlBuffer, WebGlProgram,
    WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

const VERTEX_SHADER: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;
uniform mat4 u_view_projection;
uniform mat4 u_model;
out vec3 v_normal;
out vec2 v_uv;
void main() {
    vec4 world_position = u_model * vec4(a_position, 1.0);
    gl_Position = u_view_projection * world_position;
    v_normal = normalize(mat3(u_model) * a_normal);
    v_uv = a_uv;
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 300 es
precision highp float;
in vec3 v_normal;
in vec2 v_uv;
uniform vec4 u_color;
uniform vec3 u_light_direction;
out vec4 out_color;
void main() {
    float diffuse = max(dot(normalize(v_normal), normalize(-u_light_direction)), 0.0);
    float lighting = 0.32 + diffuse * 0.68;
    out_color = vec4(u_color.rgb * lighting, u_color.a);
}
"#;

fn compile_shader(gl: &WebGl2RenderingContext, kind: u32, source: &str) -> Result<WebGlShader, JsValue> {
    let shader = gl.create_shader(kind).ok_or_else(|| JsValue::from_str("WebGL shader allocation failed"))?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);
    if gl.get_shader_parameter(&shader, WebGl2RenderingContext::COMPILE_STATUS).as_bool() != Some(true) {
        let message = gl.get_shader_info_log(&shader).unwrap_or_else(|| "Unknown shader compilation error".into());
        gl.delete_shader(Some(&shader));
        return Err(JsValue::from_str(&message));
    }
    Ok(shader)
}

fn link_program(gl: &WebGl2RenderingContext) -> Result<WebGlProgram, JsValue> {
    let vertex = compile_shader(gl, WebGl2RenderingContext::VERTEX_SHADER, VERTEX_SHADER)?;
    let fragment = compile_shader(gl, WebGl2RenderingContext::FRAGMENT_SHADER, FRAGMENT_SHADER)?;
    let program = gl.create_program().ok_or_else(|| JsValue::from_str("WebGL program allocation failed"))?;
    gl.attach_shader(&program, &vertex);
    gl.attach_shader(&program, &fragment);
    gl.link_program(&program);
    gl.delete_shader(Some(&vertex));
    gl.delete_shader(Some(&fragment));
    if gl.get_program_parameter(&program, WebGl2RenderingContext::LINK_STATUS).as_bool() != Some(true) {
        let message = gl.get_program_info_log(&program).unwrap_or_else(|| "Unknown shader link error".into());
        gl.delete_program(Some(&program));
        return Err(JsValue::from_str(&message));
    }
    Ok(program)
}

fn identity() -> [f32; 16] {
    [1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0]
}

fn multiply(a: &[f32;16], b: &[f32;16]) -> [f32;16] {
    let mut out = [0.0;16];
    for col in 0..4 { for row in 0..4 {
        out[col*4+row] = a[row] * b[col*4]
            + a[4+row] * b[col*4+1]
            + a[8+row] * b[col*4+2]
            + a[12+row] * b[col*4+3];
    }}
    out
}

fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> [f32;16] {
    let f = 1.0 / (fov_y * 0.5).tan();
    let nf = 1.0 / (near - far);
    [
        f/aspect,0.0,0.0,0.0,
        0.0,f,0.0,0.0,
        0.0,0.0,(far+near)*nf,-1.0,
        0.0,0.0,(2.0*far*near)*nf,0.0
    ]
}

fn normalize(v: [f32;3]) -> [f32;3] {
    let length = (v[0]*v[0]+v[1]*v[1]+v[2]*v[2]).sqrt().max(0.000001);
    [v[0]/length,v[1]/length,v[2]/length]
}

fn look_at(eye: [f32;3], target: [f32;3], up: [f32;3]) -> [f32;16] {
    let z = normalize([eye[0]-target[0],eye[1]-target[1],eye[2]-target[2]]);
    let x = normalize([up[1]*z[2]-up[2]*z[1],up[2]*z[0]-up[0]*z[2],up[0]*z[1]-up[1]*z[0]]);
    let y = [z[1]*x[2]-z[2]*x[1],z[2]*x[0]-z[0]*x[2],z[0]*x[1]-z[1]*x[0]];
    [
        x[0],y[0],z[0],0.0, x[1],y[1],z[1],0.0,
        x[2],y[2],z[2],0.0,
        -(x[0]*eye[0]+x[1]*eye[1]+x[2]*eye[2]),
        -(y[0]*eye[0]+y[1]*eye[1]+y[2]*eye[2]),
        -(z[0]*eye[0]+z[1]*eye[1]+z[2]*eye[2]),1.0
    ]
}

struct RenderBatch {
    id: String,
    vertex_buffer: WebGlBuffer,
    index_buffer: WebGlBuffer,
    vao: WebGlVertexArrayObject,
    index_count: i32,
    color: [f32;4],
    model: [f32;16],
}

#[wasm_bindgen]
pub struct RustWebGlRenderer {
    gl: WebGl2RenderingContext,
    canvas: HtmlCanvasElement,
    program: WebGlProgram,
    view_projection_location: WebGlUniformLocation,
    model_location: WebGlUniformLocation,
    color_location: WebGlUniformLocation,
    light_location: WebGlUniformLocation,
    batches: Vec<RenderBatch>,
    camera_position: [f32;3],
    camera_target: [f32;3],
    fov_radians: f32,
    clear_color: [f32;4],
    disposed: bool,
}

#[wasm_bindgen]
impl RustWebGlRenderer {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<RustWebGlRenderer, JsValue> {
        let context = canvas.get_context("webgl2")?
            .ok_or_else(|| JsValue::from_str("WebGL2 is unavailable"))?;
        let gl: WebGl2RenderingContext = context.dyn_into()
            .map_err(|_| JsValue::from_str("Browser returned a non-WebGL2 context"))?;
        let program = link_program(&gl)?;
        let view_projection_location = gl.get_uniform_location(&program, "u_view_projection")
            .ok_or_else(|| JsValue::from_str("Missing view-projection uniform"))?;
        let model_location = gl.get_uniform_location(&program, "u_model")
            .ok_or_else(|| JsValue::from_str("Missing model uniform"))?;
        let color_location = gl.get_uniform_location(&program, "u_color")
            .ok_or_else(|| JsValue::from_str("Missing material color uniform"))?;
        let light_location = gl.get_uniform_location(&program, "u_light_direction")
            .ok_or_else(|| JsValue::from_str("Missing lighting uniform"))?;
        gl.enable(WebGl2RenderingContext::DEPTH_TEST);
        gl.enable(WebGl2RenderingContext::CULL_FACE);
        gl.cull_face(WebGl2RenderingContext::BACK);
        gl.enable(WebGl2RenderingContext::BLEND);
        gl.blend_func(WebGl2RenderingContext::SRC_ALPHA, WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA);
        Ok(Self {
            gl, canvas, program, view_projection_location, model_location,
            color_location, light_location, batches: Vec::new(),
            camera_position: [0.0, 8.0, 18.0], camera_target: [0.0, 0.0, 0.0],
            fov_radians: 60.0_f32.to_radians(), clear_color: [0.035,0.035,0.035,1.0],
            disposed: false,
        })
    }

    /// Add a named scene batch. Input vertices use the simulator geometry format:
    /// five floats per vertex (XYZ position and UV). Rust calculates smooth
    /// vertex normals from triangle topology before uploading the GPU buffer.
    pub fn add_mesh(&mut self, id: String, vertices: &[f32], indices: &[u32],
        red: f32, green: f32, blue: f32, alpha: f32) -> Result<(), JsValue> {
        if id.is_empty() || self.batches.iter().any(|b| b.id == id) {
            return Err(JsValue::from_str("Scene batch id must be unique and non-empty"));
        }
        if vertices.is_empty() || vertices.len()%5 != 0 || indices.is_empty() || indices.len()%3 != 0 {
            return Err(JsValue::from_str("Mesh requires XYZ+UV vertices (5 floats) and triangle indices"));
        }
        let vertex_count = vertices.len()/5;
        if vertices.iter().any(|v| !v.is_finite()) || indices.iter().any(|i| *i as usize >= vertex_count) {
            return Err(JsValue::from_str("Mesh contains non-finite data or invalid indices"));
        }
        if ![red,green,blue,alpha].iter().all(|v| v.is_finite()) {
            return Err(JsValue::from_str("Material color must be finite"));
        }
        let vertex_buffer = self.gl.create_buffer().ok_or_else(|| JsValue::from_str("Vertex buffer allocation failed"))?;
        let index_buffer = self.gl.create_buffer().ok_or_else(|| JsValue::from_str("Index buffer allocation failed"))?;
        let vao = self.gl.create_vertex_array().ok_or_else(|| JsValue::from_str("Vertex array allocation failed"))?;
        let mut packed_vertices = vec![0.0_f32; vertex_count * 8];
        for (index, vertex) in vertices.chunks_exact(5).enumerate() {
            let base = index * 8;
            packed_vertices[base..base+3].copy_from_slice(&vertex[0..3]);
            packed_vertices[base+6..base+8].copy_from_slice(&vertex[3..5]);
        }
        // Accumulate area-weighted face normals, then normalize once per vertex.
        for triangle in indices.chunks_exact(3) {
            let a = triangle[0] as usize * 8;
            let b = triangle[1] as usize * 8;
            let c = triangle[2] as usize * 8;
            let ab = [packed_vertices[b]-packed_vertices[a], packed_vertices[b+1]-packed_vertices[a+1], packed_vertices[b+2]-packed_vertices[a+2]];
            let ac = [packed_vertices[c]-packed_vertices[a], packed_vertices[c+1]-packed_vertices[a+1], packed_vertices[c+2]-packed_vertices[a+2]];
            let normal = [
                ab[1]*ac[2]-ab[2]*ac[1],
                ab[2]*ac[0]-ab[0]*ac[2],
                ab[0]*ac[1]-ab[1]*ac[0],
            ];
            for vertex in [a,b,c] {
                packed_vertices[vertex+3] += normal[0];
                packed_vertices[vertex+4] += normal[1];
                packed_vertices[vertex+5] += normal[2];
            }
        }
        for vertex in packed_vertices.chunks_exact_mut(8) {
            let normal = normalize([vertex[3],vertex[4],vertex[5]]);
            vertex[3..6].copy_from_slice(&normal);
        }
        let vertex_view = unsafe { Float32Array::view(&packed_vertices) };
        let index_view = unsafe { Uint32Array::view(indices) };
        self.gl.bind_vertex_array(Some(&vao));
        self.gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&vertex_buffer));
        self.gl.buffer_data_with_array_buffer_view(WebGl2RenderingContext::ARRAY_BUFFER, &vertex_view, WebGl2RenderingContext::STATIC_DRAW);
        self.gl.bind_buffer(WebGl2RenderingContext::ELEMENT_ARRAY_BUFFER, Some(&index_buffer));
        self.gl.buffer_data_with_array_buffer_view(WebGl2RenderingContext::ELEMENT_ARRAY_BUFFER, &index_view, WebGl2RenderingContext::STATIC_DRAW);
        self.gl.enable_vertex_attrib_array(0);
        self.gl.vertex_attrib_pointer_with_i32(0,3,WebGl2RenderingContext::FLOAT,false,32,0);
        self.gl.enable_vertex_attrib_array(1);
        self.gl.vertex_attrib_pointer_with_i32(1,3,WebGl2RenderingContext::FLOAT,false,32,12);
        self.gl.enable_vertex_attrib_array(2);
        self.gl.vertex_attrib_pointer_with_i32(2,2,WebGl2RenderingContext::FLOAT,false,32,24);
        self.gl.bind_vertex_array(None);
        self.batches.push(RenderBatch {
            id, vertex_buffer, index_buffer, vao, index_count: indices.len() as i32,
            color: [red,green,blue,alpha], model: identity(),
        });
        Ok(())
    }

    pub fn set_transform(&mut self, id: &str, x: f32, y: f32, z: f32,
        yaw: f32, pitch: f32, roll: f32, scale: f32) -> Result<(), JsValue> {
        let batch = self.batches.iter_mut().find(|b| b.id == id)
            .ok_or_else(|| JsValue::from_str("Unknown scene batch id"))?;
        if ![x,y,z,yaw,pitch,roll,scale].iter().all(|v| v.is_finite()) || scale <= 0.0 {
            return Err(JsValue::from_str("Scene transform is invalid"));
        }
        let (sy,cy) = yaw.sin_cos();
        let (sp,cp) = pitch.sin_cos();
        let (sr,cr) = roll.sin_cos();
        let rotation_y = [cy,0.0,-sy,0.0, 0.0,1.0,0.0,0.0, sy,0.0,cy,0.0, 0.0,0.0,0.0,1.0];
        let rotation_x = [1.0,0.0,0.0,0.0, 0.0,cp,sp,0.0, 0.0,-sp,cp,0.0, 0.0,0.0,0.0,1.0];
        let rotation_z = [cr,sr,0.0,0.0, -sr,cr,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0];
        let mut model = multiply(&multiply(&rotation_y,&rotation_x),&rotation_z);
        for i in 0..3 { model[i] *= scale; model[4+i] *= scale; model[8+i] *= scale; }
        model[12]=x; model[13]=y; model[14]=z;
        batch.model = model;
        Ok(())
    }

    pub fn remove_mesh(&mut self, id: &str) -> bool {
        if let Some(index) = self.batches.iter().position(|b| b.id == id) {
            let batch = self.batches.remove(index);
            self.gl.delete_buffer(Some(&batch.vertex_buffer));
            self.gl.delete_buffer(Some(&batch.index_buffer));
            self.gl.delete_vertex_array(Some(&batch.vao));
            true
        } else { false }
    }

    pub fn clear_scene(&mut self) {
        for batch in self.batches.drain(..) {
            self.gl.delete_buffer(Some(&batch.vertex_buffer));
            self.gl.delete_buffer(Some(&batch.index_buffer));
            self.gl.delete_vertex_array(Some(&batch.vao));
        }
    }

    pub fn set_camera(&mut self, px: f32, py: f32, pz: f32,
        tx: f32, ty: f32, tz: f32, fov_degrees: f32) -> Result<(), JsValue> {
        if ![px,py,pz,tx,ty,tz,fov_degrees].iter().all(|v| v.is_finite()) || !(5.0..=120.0).contains(&fov_degrees) {
            return Err(JsValue::from_str("Camera parameters are invalid"));
        }
        self.camera_position=[px,py,pz]; self.camera_target=[tx,ty,tz];
        self.fov_radians=fov_degrees.to_radians();
        Ok(())
    }

    pub fn set_clear_color(&mut self, red: f32, green: f32, blue: f32, alpha: f32) -> Result<(), JsValue> {
        if ![red,green,blue,alpha].iter().all(|v| v.is_finite()) {
            return Err(JsValue::from_str("Clear color must be finite"));
        }
        self.clear_color=[red,green,blue,alpha];
        Ok(())
    }

    pub fn render(&mut self, width: u32, height: u32) {
        if self.disposed || width==0 || height==0 { return; }
        if self.canvas.width()!=width { self.canvas.set_width(width); }
        if self.canvas.height()!=height { self.canvas.set_height(height); }
        self.gl.viewport(0,0,width as i32,height as i32);
        self.gl.clear_color(self.clear_color[0],self.clear_color[1],self.clear_color[2],self.clear_color[3]);
        self.gl.clear(WebGl2RenderingContext::COLOR_BUFFER_BIT|WebGl2RenderingContext::DEPTH_BUFFER_BIT);
        if self.batches.is_empty() { return; }
        let projection=perspective(self.fov_radians,width as f32/height as f32,0.1,100000.0);
        let view=look_at(self.camera_position,self.camera_target,[0.0,1.0,0.0]);
        let view_projection=multiply(&projection,&view);
        self.gl.use_program(Some(&self.program));
        self.gl.uniform_matrix4fv_with_f32_array(Some(&self.view_projection_location),false,&view_projection);
        self.gl.uniform3f(Some(&self.light_location),-0.35,-1.0,-0.25);
        for batch in &self.batches {
            self.gl.uniform_matrix4fv_with_f32_array(Some(&self.model_location),false,&batch.model);
            self.gl.uniform4f(Some(&self.color_location),batch.color[0],batch.color[1],batch.color[2],batch.color[3]);
            self.gl.bind_vertex_array(Some(&batch.vao));
            self.gl.draw_elements_with_i32(WebGl2RenderingContext::TRIANGLES,batch.index_count,WebGl2RenderingContext::UNSIGNED_INT,0);
        }
        self.gl.bind_vertex_array(None);
    }

    pub fn batch_count(&self) -> usize { self.batches.len() }

    pub fn dispose(&mut self) {
        if self.disposed { return; }
        self.clear_scene();
        self.gl.delete_program(Some(&self.program));
        self.disposed=true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_matrix_is_correct() { assert_eq!(identity()[0],1.0); assert_eq!(identity()[5],1.0); assert_eq!(identity()[10],1.0); assert_eq!(identity()[15],1.0); }
    #[test]
    fn matrix_multiplication_preserves_identity() {
        let m=identity(); assert_eq!(multiply(&m,&m),m);
    }
    #[test]
    fn camera_projection_is_finite() {
        let p=perspective(60.0_f32.to_radians(),1.6,0.1,10000.0);
        assert!(p.iter().all(|v|v.is_finite()));
    }
}
