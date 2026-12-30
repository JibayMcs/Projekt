# Protection des shaders contre les boucles infinies

Un shader qui ne finit pas fige le GPU jusqu'à la réinitialisation du pilote. Projekt borne donc les
boucles du code écrit par l'utilisateur ou par l'IA : au-delà de **16 384 itérations par pixel,
sommet ou thread de compute**, elles s'arrêtent et le shader continue. L'image s'affiche, et le nœud
porte un avertissement.

Code : `crates/projekt-engine/src/shader_guard.rs` (constante `LOOP_BUDGET`), tests dans
`shader_guard_tests.rs`. Mesures : [`performance.md`](../performance.md).

## Ce qui est protégé

| Nœud | Protégé | Avertissement |
|---|---|---|
| `texture.shader` | oui | oui |
| `texture.glsl` | oui | oui |
| `geometry.shader_material`, shader de `geometry.material` (couleur, déplacement, ombres) | oui | non |
| compute utilisateur, par `ComputePipeline::compile_guarded` | oui | oui |
| `texture.compute`, par `ComputePipeline::compile_guarded_passes` : les passages d'une image se partagent le budget | oui | oui |

Les shaders internes de Projekt ne passent pas par la protection.

## Fonctionnement

1. **L'original est compilé tel quel.** Une erreur garde donc son message et les lignes du code saisi.
   Créer un module n'exécute rien sur le GPU.
2. **Le module naga est transformé.** Chaque boucle à compter commence par :

   ```wgsl
   if iterations >= 16384u { overrun = 1u; break; }
   iterations = iterations + 1u;
   ```

   `iterations` est une variable privée : une par invocation, partagée par toutes les fonctions. Les
   boucles imbriquées et les fonctions appelées puisent dans le même budget.
3. **Le module transformé est donné à wgpu** (fonctionnalité `naga-ir`), sans repasser par du texte.
   wgpu le valide de nouveau.

### Pourquoi `break`

Une lecture à dérivée implicite (`textureSample`, `dpdx`) doit rester dans un flot uniforme. L'analyse
de naga ne suit que `return` et `discard` : un `break` qui dépend des données ne rend invalide aucune
lecture placée dans la boucle ou après elle (test `implicit_derivatives_in_and_after_a_loop_stay_valid`).

**Repli** : si un module accepté par wgpu ne pouvait pas être protégé, il serait **refusé** avec une
erreur sur le nœud (`engine.shader_guard.failed`), jamais exécuté sans protection. Aucun cas connu.

### Boucles non comptées

Une boucle `for (var i = A; i < B; i += C)` à constantes finit toujours. Si elle totalise 64
itérations au plus, boucles imbriquées et fonctions appelées comprises, elle reste telle quelle et le
pilote peut la dérouler. Les conditions exactes sont dans `constant_trips`. Au moindre doute, la
boucle est comptée : une erreur ici laisserait passer une boucle infinie, donc toute nouvelle forme
reconnue doit venir avec ses contre-exemples dans `short_constant_loops_are_left_alone`.

### Boucles avec barrière (compute)

Elles ont leur propre compteur. Tous les threads d'un groupe les parcourent ensemble, donc ils en
sortent ensemble. Avec le compteur commun, un thread qui a plus travaillé ailleurs sortirait le
premier et les autres l'attendraient à la barrière.

## Avertissement

Un pixel qui dépasse son budget écrit 1 dans un tampon de 4 octets (groupe 1, binding 0). Ce tampon
est copié après la passe et relu de façon asynchrone : l'avertissement arrive une image ou plus après
le dessin, sans jamais attendre le GPU. Un GPU qui n'autorise pas l'écriture depuis un fragment perd
seulement l'avertissement.

Les matériaux 3D n'en ont pas : un fragment qui écrit dans un tampon perd le test de profondeur
anticipé, ce qui coûterait cher à toute la scène.

## Utilisation pour un nœud compute

```rust
let pipeline = ComputePipeline::compile_guarded(device, "projekt.user_compute", &source, "main", &types)?;
// À chaque évaluation, comme un pipeline ordinaire :
ctx.compute(&pipeline, &bindings, groups);
// Dans Operator::warning :
pipeline.loop_warning()
```

- Les ressources du nœud restent dans le groupe 0 ; le groupe 1 est réservé.
- Placer le code de l'utilisateur au début de la source, pour que les lignes d'erreur soient les siennes.
- Pour un rendu 3D, donner `Render3dConfig::user_code` : la longueur du code utilisateur en tête de
  source. Seules ses fonctions sont alors transformées, pas les boucles du moteur.

## Limites

- Le budget borne le nombre d'itérations, pas le temps. Un corps de boucle très lourd en haute
  résolution peut encore donner une image lente, surtout sur un GPU intégré.
- Un shader légitime au-delà du budget (path tracer à nombreux échantillons) est coupé, avec
  l'avertissement. Répartir les échantillons sur plusieurs images, ou augmenter `LOOP_BUDGET`.
- Des appels de fonctions en cascade sans boucle (chacune en appelle deux autres, et ainsi de suite)
  ne sont pas comptés. WGSL et GLSL interdisent la récursion : un tel code finit toujours.
- Le module est déclaré dans `fullscreen.rs` avec `#[path]`, car `lib.rs` était réservé à une autre
  tâche au moment de l'écriture. Il peut y être déplacé.
