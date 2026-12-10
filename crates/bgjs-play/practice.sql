-- The jump kit, as premade gear templates of the server's own kind (vmangos): one per class,
-- each with Gnomish Rocket Boots, the Parachute Cloak and Goblin Rocket Boots.
--
-- The server's `.character premade gear <entry>` gives a character a template: it takes off what
-- is worn, puts the items on (the second pair of boots goes to the bags), and raises whatever the
-- items ask for to what they ask (Engineering, to 225). The addon's `/kit` sends that command, so
-- a character needs no skill or item set by hand.
--
-- An entry is 7000 + the class's number; role 0 is none of the server's four roles. The world
-- server reads these tables when it starts. `play.ps1` applies this file to the world database
-- when the templates are not there, and restarts the world server. Applying it again changes
-- nothing.
--
--   docker compose exec -T database mariadb -umangos -pmangos mangos < crates/bgjs-play/practice.sql
--
-- `crates/bgjs-sim/addon/check.sh` holds the addon to the entries below.

DELETE FROM `player_premade_item` WHERE `entry` BETWEEN 7001 AND 7011;
DELETE FROM `player_premade_item_template` WHERE `entry` BETWEEN 7001 AND 7011;

INSERT INTO `player_premade_item_template` (`entry`, `class`, `level`, `role`, `name`) VALUES
(7001, 1, 60, 0, 'jump-kit'),
(7002, 2, 60, 0, 'jump-kit'),
(7003, 3, 60, 0, 'jump-kit'),
(7004, 4, 60, 0, 'jump-kit'),
(7005, 5, 60, 0, 'jump-kit'),
(7007, 7, 60, 0, 'jump-kit'),
(7008, 8, 60, 0, 'jump-kit'),
(7009, 9, 60, 0, 'jump-kit'),
(7011, 11, 60, 0, 'jump-kit');

INSERT INTO `player_premade_item` (`entry`, `item`, `enchant`, `team`) VALUES
(7001, 10724, 0, 0),
(7001, 10518, 0, 0),
(7001, 7189, 0, 0),
(7002, 10724, 0, 0),
(7002, 10518, 0, 0),
(7002, 7189, 0, 0),
(7003, 10724, 0, 0),
(7003, 10518, 0, 0),
(7003, 7189, 0, 0),
(7004, 10724, 0, 0),
(7004, 10518, 0, 0),
(7004, 7189, 0, 0),
(7005, 10724, 0, 0),
(7005, 10518, 0, 0),
(7005, 7189, 0, 0),
(7007, 10724, 0, 0),
(7007, 10518, 0, 0),
(7007, 7189, 0, 0),
(7008, 10724, 0, 0),
(7008, 10518, 0, 0),
(7008, 7189, 0, 0),
(7009, 10724, 0, 0),
(7009, 10518, 0, 0),
(7009, 7189, 0, 0),
(7011, 10724, 0, 0),
(7011, 10518, 0, 0),
(7011, 7189, 0, 0);
