use bevy::{color::palettes::tailwind::PURPLE_400, prelude::*};
use nalgebra::{ComplexField, UnitComplex, Vector2};

use crate::{
    game::player::Player,
    physics::{PhysicPosition, PhysicsStates, RigidBodyComp},
};

pub struct TestPlugin;

impl Plugin for TestPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_player_spawn)
            .add_systems(Update, move_test_display);
    }
}

#[derive(Debug, Component, Deref)]
struct TestDisplay(Entity);

fn on_player_spawn(
    event: On<Add, Player>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let mesh = meshes.add(Circle::new(2.));
    let mat = materials.add(Color::from(PURPLE_400));
    commands.spawn((
        TestDisplay(event.entity),
        Mesh2d(mesh),
        MeshMaterial2d(mat),
        Transform::default(),
    ));
}

fn move_test_display(
    q_test_display: Query<(&mut Transform, &TestDisplay)>,
    q_player: Query<&RigidBodyComp, With<Player>>,
    physics: Res<PhysicsStates>,
) {
    for (mut transform, test_display) in q_test_display {
        let player_rbc = q_player.get(**test_display).unwrap();
        let player_rb = &physics.bodies[player_rbc.rb_handle];
        let player_pos = player_rb.translation();
        let player_rot = player_rb.rotation();
        let direction = player_rot * Vector2::new(2., 0.);
        let new_translation = player_pos + direction;
        transform.translation = vec3(new_translation.x, new_translation.y, 0.);
    }
}
