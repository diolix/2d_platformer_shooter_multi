Jeu incremental dans l'espace ou l'on doit améliorer son vaisseau, en minant des astéroid,
pour découvrire d'autre planet et finalement sortir du système solaire.

Le jeu est 2d style platformer avec de la physics.
Les asteroid orbite autour des planetes et le joueur a plusieurs outils pour les détruire :
- Un laser a courte portée qui fait peu de dégat a un asteroid
- Un lance grenade qui lance une grenade qui explose au contact du sol ou d'un asteroid

Le joueur se déplace autour de la planète et a des propulseur pour se déplacer sur les coté
et un jetpack. Il peut aussi utiliser le lance grenade pour se propulser.

Le joueur peut progresser lorsqu'il va sur son vaisseau (un second lieu, `T`
pour s'y téléporter), il a plusieurs améliorations :
- Dégat laser
- Dégat lance grenade (le déblocage du lance-grenades se paie en **lingots**)
- Jetpack
- Oxygène (durée du réservoir, borne le séjour sur la planète)
- Inventory
- ...

Deux monnaies : le **minerai**, gagné sur les rochers normaux, et le **lingot**,
gagné sur les **rochers dorés** — plus gros (rayon 30), plus résistants (6 PV),
d'orés, vivant dans une **bande d'altitude plus haute** (3400–4400 u).

La boucle est que le joueur commence par miner les asteroid qui ont une faible altitude
vers la planète. Améliore ses deplacements et les dégats qu'il fait au astéroid.
Puis va miner ceux qui sont plus haut en altitude et plus resistant (et les
rochers dorés, encore plus hauts et plus durs, qui donnent des lingots).

Apres assez d'amélioration, il peut sortir de la planète et aller vers une autre planet pour
recommencer le processus.

Les astéroid sont des rigidbody qui ne sont pas affecté par la gravité
de la planete (pas comme le joueur). Ils sont flotant et tourne autour de la planète
mais peuvent entrer en collisison avec le joueur et eux-meme.

Le joueur peux recharcher le fuel de son jetpack s'il est soit sur le sol de la lune ou sur
un asteroid.
