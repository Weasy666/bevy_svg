//! Contains the plugin and its helper types.
//!
//! The [`Svg2dBundle`](crate::bundle::Svg2dBundle) provides a way to display an `SVG`-file
//! with minimal boilerplate.
//!
//! ## How it works
//! The user creates/loades a [`Svg2dBundle`](crate::bundle::Svg2dBundle) in a system.
//!
//! Then, in the [`Set::SVG`](Set::SVG), a mesh is created for each loaded [`Svg`] bundle.
//! Each mesh is then extracted in the [`RenderSet::Extract`](bevy::render::RenderSet) and added to the
//! [`RenderWorld`](bevy::render::RenderWorld).
//! Afterwards it is queued in the [`RenderSet::Queue`](bevy::render::RenderSet) for actual drawing/rendering.

use bevy::{
    app::{App, Plugin},
    asset::{AssetEvent, Assets, Handle},
    ecs::{
        entity::Entity,
        message::MessageReader,
        query::{Added, Changed, Or},
        schedule::{IntoScheduleConfigs, SystemSet},
        system::{Commands, Query, Res, ResMut},
    },
    log::debug,
    mesh::Mesh,
    prelude::Last,
};

#[cfg(feature = "2d")]
use bevy::mesh::Mesh2d;

#[cfg(feature = "3d")]
use bevy::mesh::Mesh3d;

#[cfg(feature = "2d")]
use crate::render::Svg2d;
#[cfg(feature = "3d")]
use crate::render::Svg3d;

use crate::{
    origin::{self, Origin, OriginMeshes},
    render,
    svg::Svg,
};

/// Set in which [`Svg`](crate::prelude::Svg2d)s get drawn.
#[derive(Debug, Hash, PartialEq, Eq, Clone, SystemSet)]
pub struct SvgSet;

/// A plugin that makes sure your [`Svg`]s get rendered
pub struct SvgRenderPlugin;

impl Plugin for SvgRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OriginMeshes>()
            .add_systems(Last, (origin::apply_origin, svg_mesh_linker.in_set(SvgSet)))
            .add_plugins(render::SvgPlugin);
    }
}

// Query items of one dimension. When its feature is disabled, `()` takes their place.
#[cfg(feature = "2d")]
pub(crate) type OptionalSvg2d = Option<&'static Svg2d>;
#[cfg(not(feature = "2d"))]
pub(crate) type OptionalSvg2d = ();
#[cfg(feature = "3d")]
pub(crate) type OptionalSvg3d = Option<&'static Svg3d>;
#[cfg(not(feature = "3d"))]
pub(crate) type OptionalSvg3d = ();
#[cfg(feature = "2d")]
pub(crate) type OptionalMesh2d = Option<&'static mut Mesh2d>;
#[cfg(not(feature = "2d"))]
pub(crate) type OptionalMesh2d = ();
#[cfg(feature = "3d")]
pub(crate) type OptionalMesh3d = Option<&'static mut Mesh3d>;
#[cfg(not(feature = "3d"))]
pub(crate) type OptionalMesh3d = ();

/// Gets the [`Svg`] handle from an [`OptionalSvg2d`] or [`OptionalSvg3d`] query item.
pub(crate) trait SvgHandle {
    fn svg_handle(&self) -> Option<&Handle<Svg>>;
}

#[cfg(feature = "2d")]
impl SvgHandle for Option<&Svg2d> {
    fn svg_handle(&self) -> Option<&Handle<Svg>> {
        self.map(|x| &x.0)
    }
}

#[cfg(feature = "3d")]
impl SvgHandle for Option<&Svg3d> {
    fn svg_handle(&self) -> Option<&Handle<Svg>> {
        self.map(|x| &x.0)
    }
}

impl SvgHandle for () {
    fn svg_handle(&self) -> Option<&Handle<Svg>> {
        None
    }
}

type SvgMeshComponents = (
    Entity,
    OptionalSvg2d,
    OptionalSvg3d,
    &'static Origin,
    OptionalMesh2d,
    OptionalMesh3d,
);

#[cfg(all(feature = "2d", feature = "3d"))]
type SvgHandleChanged = Or<(Changed<Svg2d>, Changed<Svg3d>, Added<Svg2d>, Added<Svg3d>)>;
#[cfg(all(feature = "2d", not(feature = "3d")))]
type SvgHandleChanged = Or<(Changed<Svg2d>, Added<Svg2d>)>;
#[cfg(all(not(feature = "2d"), feature = "3d"))]
type SvgHandleChanged = Or<(Changed<Svg3d>, Added<Svg3d>)>;

/// Bevy system which queries for all [`Svg`] bundles and adds the correct [`Mesh`] to them.
#[cfg_attr(not(all(feature = "2d", feature = "3d")), allow(unused_variables))]
fn svg_mesh_linker(
    mut commands: Commands,
    mut svg_events: MessageReader<AssetEvent<Svg>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut origin_meshes: ResMut<OriginMeshes>,
    svgs: Res<Assets<Svg>>,
    mut query: Query<SvgMeshComponents>,
    changed_handles: Query<Entity, SvgHandleChanged>,
) {
    for event in svg_events.read() {
        match event {
            AssetEvent::Added { .. } => (),
            AssetEvent::LoadedWithDependencies { id } => {
                for (.., origin, mesh_2d, mesh_3d) in
                    query.iter_mut().filter(|(_, svg_2d, svg_3d, ..)| {
                        svg_2d
                            .svg_handle()
                            .or_else(|| svg_3d.svg_handle())
                            .is_some_and(|x| x.id() == *id)
                    })
                {
                    let svg = svgs.get(*id).unwrap();
                    debug!(
                        "Svg `{}` created. Adding mesh component to entity.",
                        svg.name
                    );
                    let target = origin_meshes.get_or_insert(*id, svg, origin, &mut meshes);
                    #[cfg(feature = "2d")]
                    if let Some(mut mesh) = mesh_2d {
                        mesh.0 = target.clone();
                    }
                    #[cfg(feature = "3d")]
                    if let Some(mut mesh) = mesh_3d {
                        mesh.0 = target;
                    }
                }
            }
            AssetEvent::Modified { id } => {
                origin_meshes.remove_svg(*id);
                for (.., origin, mesh_2d, mesh_3d) in
                    query.iter_mut().filter(|(_, svg_2d, svg_3d, ..)| {
                        svg_2d
                            .svg_handle()
                            .or_else(|| svg_3d.svg_handle())
                            .is_some_and(|x| x.id() == *id)
                    })
                {
                    let svg = svgs.get(*id).unwrap();
                    debug!(
                        "Svg `{}` modified. Changing mesh component of entity.",
                        svg.name
                    );
                    let target = origin_meshes.get_or_insert(*id, svg, origin, &mut meshes);
                    #[cfg(feature = "2d")]
                    if let Some(mut mesh) = mesh_2d.filter(|mesh| mesh.0 != target) {
                        let old_mesh = mesh.0.clone();
                        mesh.0 = target.clone();
                        meshes.remove(&old_mesh);
                    }
                    #[cfg(feature = "3d")]
                    if let Some(mut mesh) = mesh_3d.filter(|mesh| mesh.0 != target) {
                        let old_mesh = mesh.clone();
                        mesh.0 = target;
                        meshes.remove(&old_mesh);
                    }
                }
            }
            AssetEvent::Removed { id } => {
                origin_meshes.remove_svg(*id);
                for (entity, ..) in query.iter_mut().filter(|(_, svg_2d, svg_3d, ..)| {
                    svg_2d
                        .svg_handle()
                        .or_else(|| svg_3d.svg_handle())
                        .is_some_and(|x| x.id() == *id)
                }) {
                    commands.entity(entity).despawn();
                }
            }
            AssetEvent::Unused { .. } => {
                // TODO: does anything need done here?
            }
        }
    }

    // Ensure all correct meshes are set for entities which have had modified handles
    for entity in changed_handles.iter() {
        let Ok((.., svg_2d, svg_3d, origin, mesh_2d, mesh_3d)) = query.get_mut(entity) else {
            continue;
        };
        let Some(handle) = svg_2d.svg_handle().or_else(|| svg_3d.svg_handle()) else {
            continue;
        };
        let Some(svg) = svgs.get(handle) else {
            continue;
        };
        debug!(
            "Svg handle for entity `{:?}` modified. Changing mesh component of entity.",
            entity
        );
        let target = origin_meshes.get_or_insert(handle.id(), svg, origin, &mut meshes);
        #[cfg(feature = "2d")]
        if let Some(mut mesh) = mesh_2d {
            mesh.0 = target.clone();
        }
        #[cfg(feature = "3d")]
        if let Some(mut mesh) = mesh_3d {
            mesh.0 = target;
        }
    }
}
