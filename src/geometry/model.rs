use super::mesh::Vertex;

pub fn load_obj(path: &str) -> Result<(Vec<Vertex>, Vec<u32>), String> {
    let (models, _materials) = tobj::load_obj(crate::find_asset(path), &tobj::GPU_LOAD_OPTIONS)
        .map_err(|e| format!("Couldn't load model {path}: {e}"))?;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for model in &models {
        let mesh = &model.mesh;
        let base: u32 = vertices.len().try_into().unwrap();

        let vertex_count = mesh.positions.len() / 3;
        for i in 0..vertex_count {
            let position = [mesh.positions[i * 3], mesh.positions[i * 3 + 1], mesh.positions[i * 3 + 2]];
            let normal = if mesh.normals.len() >= (i + 1) * 3 {
                [mesh.normals[i * 3], mesh.normals[i * 3 + 1], mesh.normals[i * 3 + 2]]
            } else {
                [0.0; 3]
            };
            let tex_coord = if mesh.texcoords.len() >= (i + 1) * 2 {
                [mesh.texcoords[i * 2], mesh.texcoords[i * 2 + 1]]
            } else {
                [0.0; 2]
            };
            vertices.push(Vertex::new(position, normal, tex_coord));
        }

        indices.extend(mesh.indices.iter().map(|i| i + base));
    }

    if indices.is_empty() {
        return Err(format!("Model {path} has no triangles"));
    }

    Ok((vertices, indices))
}
