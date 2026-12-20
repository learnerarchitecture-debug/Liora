'use strict';
// Generates liora/core/liora-crypto/src/words.rs — the 1024-word verification-phrase
// list (doc 06 §5.3). Validation: lowercase ASCII a-z, length 2..=9, unique.
// Deterministic: first-seen order wins; the first 1024 validated candidates are used.
// The ORDER is normative (phrase indices depend on it — TV-03); never reorder casually.
const fs = require('fs');
const path = require('path');

const categories = {
  animals: `
ant ape bass bear bee bird bison boar butterfly camel cat chick chimp cobra cow coyote
crab crane crow deer dog dolphin dove duck eagle eel egret elk falcon finch fish fox frog
gecko goose gopher gull hamster hawk heron horse hound ibis jackal jay koala lamb lark
lemur lion lizard lynx moose mouse mule newt otter owl ox panda parrot pigeon puffin quail
rabbit raven robin seal shark sheep skunk sloth snail snake squid swan tiger toad trout tuna
turtle walrus wasp whale wolf wombat zebra badger bat beetle buffalo chicken dragonfly fawn
ferret flamingo fowl goat hare hedgehog hen hornet jaguar kestrel krill llama macaw magpie
marmot meerkat narwhal okapi orca ostrich oyster panther parakeet pheasant pig platypus
rooster shrimp spider starling stork turkey tortoise viper vole weevil worm wren yak
giraffe leopard panther cheetah antelope porcupine opossum raccoon squirrel beaver marten
fisher muskrat lemming mustang hippo beluga octopus mussel scallop urchin
jellyfish anemone plankton cricket locust mantis aphid flea tick moth ladybug firefly
gnat midge mite louse bug grub larva cocoon canary tern osprey toucan swan goose duck
`,
  nature: `
air aurora autumn bay beach bloom breeze canyon cave cliff cloud coast creek dune desert
dew dusk dawn field fjord forest fog frost glacier grove gulf harbor hill hollow island
inlet lake lagoon meadow marsh mesa mist moon morning mountain ocean peak plain plateau
pond prairie rain rapids reef ridge river sand shore sky snow spring squall stream summer
surf swamp terrace thicket tide timber valley vista volcano wave wetland wood stone water
fire earth storm sun lunar comet meteor nebula galaxy orbit zenith horizon canyon delta
oasis summit ridge canyon meadow tundra steppe savanna prairie glade orchard thicket
`,
  plants_food: `
apple apricot asparagus avocado bacon bagel banana basil bean beet berry biscuit broth
brownie cabbage carrot cashew celery cereal cheese cherry chili cocoa coconut coffee corn
cookie cumin curry date doughnut durian egg edamame endive fennel fig flour garlic ginger
granola grape guava herb honey jasmine jicama juniper kale lemon lentil lettuce lime mango
maple melon mint nectarine noodle nutmeg oat olive onion orange oregano palm pancake papaya
pasta peach pear pecan pepper persimmon pickle plum potato pumpkin quinoa radish raisin
rhubarb rice rosemary sage sesame shallot spinach sprout squash sugar sushi thyme toast
tomato turmeric turnip walnut wheat yeast yam zucchini almond walnut hazel pecan peanut
pistachio saffron basil chive dill parsley tarragon oregano mint
`,
  objects: `
anchor apron arrow axle backpack bag badge basket battery bell bench bike blanket blender
boat board bolt book bottle bowl box brick bridge broom brush bucket bulb button cable
camera candle cannon canvas car card carton case cast chair chalk clock cloth coat compass
computer cooker cord cork couch counter cover crate crayon cup curtain cushion cutlery
dagger desk dial dice dish dock door drawer drill drum dust easel engine envelope eraser
fan faucet feather fence file film finger flag flask floor flute foam folder fork frame
funnel game garden gate gear gift glass glove grip guitar hammer hand handle harness hat
helmet hinge hook horn hose hourglass iron jar key keyboard laptop lens lever lid light
lock magnifier map marble mat medal mirror mitten modem money monitor mop motor mug nail
napkin needle notebook nozzle oven packet paddle paint paper parcel pen pencil piano pillow
pin pipe plate pocket poster pot printer puzzle radio ramp razor remote ring robot rocket
roller rope saddle saucer scarf scoop screen screw seat shovel sieve sink sketch sleeve
slider spoon stamp stencil sticker stool stove strap string table tablet tank tape target
kettle tile timer tool tooth torch towel tray triangle tripod trophy truck tube valve vase
violin wallet wand watch wheel window wire wrench yarn
`,
  places: `
attic barn basement cabin castle city clinic college corner court den depot factory farm
forum gallery garage hall hangar home hotel house hut inn junction kitchen library loft
lobby mall museum office patio plaza port school shrine shed studio store street square
stadium station tower town trail terminal theatre villa village wharf yard
`,
  people: `
actor author baker barber chef coach dentist doctor driver farmer guide hero judge knight
merchant miner nurse painter pilot plumber poet porter rider sailor scholar sculptor singer
smith soldier student teacher waiter writer artist baby child cousin family friend guest
host neighbor parent people person queen relative sister aunt uncle visitor
`,
  adjectives: `
amber azure black blonde blue bold brave bright broad brown bulky calm candid crimson curly
cyan dark deep eager early east easy elegant empty equal fair false far fast fat flat
fluffy fond free fresh full funny gentle giant golden graceful great green grey happy hard
harsh heavy high honest hot huge icy idle immense inner iris jolly juicy kind large last
late lazy lean light little live local lonely loose loud loyal lucky mild modern moist
monthly muffled mutual narrow native near neat new nice noble north odd old open oral outer
oval pale partial past perfect proud public pure quiet quick rapid rare raw ready real red
rich right rigid rocky rough round royal rude rugged rural sacred safe sandy scarce serious
severe sharp shiny shy silent silky simple single skillful slow small smart smooth soft
solar solid sorry sound south sparse special swift tame tan teal tender thick thin tight
tiny total tough true vast warm weak weekly weird west white whole wicked wild wise young
`,
  verbs: `
accept adapt agree align allow arrive ask attach avoid bake balance ban bend bind bloom
blow boil border borrow bounce bow brace brake branch break bring broadcast build burn buy
calculate call carry catch cause challenge chase check cheer chew choose clamp clap clean
clear climb clip close collect color combine compare compile complete comply convey copy
correct cough count cover crack create creep cross crowd cut cycle damage dance delay
deliver design detail detect develop dig dip discover discuss display divide double drag
drain draw dream dress drink drive drop dry earn edit elevate enable encode end enjoy
ensure enter erase escape even examine exceed exchange excite excuse execute expand expect
explain explore extend extract fade fasten feed feel fetch fill filter find finish fit fix
flash float fold follow force forget forgive form freeze front gain gather gaze
generate give glide glow grab grade grant grasp greet grind guide handle hang haunt heal
hear heat help hide highlight hint hire hit hold hop hover hunt hurry hurt identify imagine
impact import impose improve include increase index indicate inform input insert inspect
install invite involve join joke judge jump keep kick knock know label land laugh launch
lead leak learn leave lend level lift limit link list listen live load loan look loop lose
love lower multiply navigate need negate notice notify note number obey observe obtain
occur offer orbit order organize origin overlap pack park part pass paste patch pause peel
permit pick place plan plant play plead please plug point polish pour practice praise
prepare present press pretend prevent preview print proceed process produce profile
progress project promote prompt protect prove provide pull pump punch punish purchase push
qualify queue quit quote race raise reach read realize rebuild recall receive record
recover reduce refer reflect refresh refuse regard register regret regular relate relax
release remain remember remove render renew rent repair repeat replace reply report require
rescue research resemble reset resist resolve resort respect respond restart restore result
resume retain retire return reveal reverse review revise revive reward ride rise risk roll
root rotate route rub ruin rule run rush sanitize satisfy save say scan scare scatter scene
scheme scope score scratch search season second secret section secure see seek seize select
send sense serve settle shade shape share shave sharpen shelve shell shift shine ship shout
show shrink shut sight sign silence sing site skip slide slip smell smile smoke snap sneak
sniff soak solve sort spare spark speak speed spell spend spill spin split spoil spot spray
spread squeeze stable staff stage stain stand star start state stay steal steam stem step
stick stiff still stir stock stop story straight strange stretch strict strike strip stripe
strong struggle study stuff style subject submit succeed sudden suffer suggest suit supply
support suppose surface surprise survey switch symbol sync system tackle take talk tap task
taste teach team tear tell temper tend term test thank think throw thrust tie tighten tilt
time tip title topic touch tour trace track trade train transfer transit trap travel treat
trend trial trick trip triumph trouble trust turn twist type unify union unit update
upgrade upload urge use usual verify version view visit voice volume vote wait wake walk
wander want warn wash waste wear weather weave weigh welcome well wet win wind wing wipe
wish witness wonder work wrap write
`,
};

const seen = new Set();
const order = [];
for (const [cat, text] of Object.entries(categories)) {
  for (let w of text.split(/\s+/)) {
    w = w.trim().toLowerCase();
    if (!w) continue;
    if (!/^[a-z]{2,9}$/.test(w)) {
      console.error(`INVALID word in ${cat}: ${JSON.stringify(w)}`);
      process.exit(1);
    }
    if (!seen.has(w)) {
      seen.add(w);
      order.push({ w, cat });
    }
  }
}

console.log('unique valid candidates: ' + order.length);
if (order.length < 1024) {
  console.error('SHORT by ' + (1024 - order.length));
  process.exit(1);
}
const kept = order.slice(0, 1024);
const dropped = order.slice(1024);
const droppedCats = [...new Set(dropped.map(d => d.cat))];
console.log('kept: 1024, dropped: ' + dropped.length + ' (categories: ' + droppedCats.join(', ') + ')');

// Emit words.rs
const out = [];
out.push('//! 1024-word list for pairing verification phrases (doc 06 §5.3).');
out.push('//!');
out.push('//! Short, unambiguous English words; no offensive or confusable terms.');
out.push('//! Generated deterministically by `tools/gen-words.cjs` (first-seen order');
out.push('//! wins among validated candidates). **The order is normative**: phrase');
out.push('//! indices map into this array (TV-03 pins exact phrase strings), so never');
out.push('//! reorder or edit entries without regenerating the test vectors.');
out.push('');
out.push('#![forbid(unsafe_code)]');
out.push('');
out.push('/// 1024 words; array index = 10-bit phrase value (doc 06 §5.3).');
out.push('pub const WORDS: [&str; 1024] = [');
for (let i = 0; i < kept.length; i += 8) {
  const chunk = kept.slice(i, i + 8).map(k => `"${k.w}"`).join(', ');
  out.push('    ' + chunk + ',');
}
out.push('];');
out.push('');
out.push('#[cfg(test)]');
out.push('mod tests {');
out.push('    use super::*;');
out.push('');
out.push('    #[test]');
out.push('    fn word_list_is_valid() {');
out.push('        assert_eq!(WORDS.len(), 1024);');
out.push('        let mut seen = std::collections::HashSet::new();');
out.push('        for w in WORDS {');
out.push('            assert!(!w.is_empty() && w.len() <= 9, "word length out of range: {w}");');
out.push('            assert!(');
out.push('                w.bytes().all(|b| b.is_ascii_lowercase()),');
out.push('                "word must be lowercase ASCII: {w}"');
out.push('            );');
out.push('            assert!(seen.insert(w), "duplicate word: {w}");');
out.push('        }');
out.push('    }');
out.push('}');
out.push('');

const dest = path.resolve(__dirname, '..', 'core', 'liora-crypto', 'src', 'words.rs');
fs.writeFileSync(dest, out.join('\n'), 'utf8');
console.log('wrote ' + dest);
