# specta-valibot

Validate JSON in TypeScript with Valibot schemas generated from your Rust types. Add `specta-valibot`, `specta-serde`, and `specta` with its `derive` feature. Install `valibot` where the generated module will run.

```rust
use specta::{Type, Types};
use specta_valibot::Valibot;

#[derive(Type)]
struct Task {
    title: String,
    done: bool,
}

fn main() -> Result<(), specta_valibot::Error> {
    let types = Types::default().register::<Task>();
    Valibot::default().export_to("tasks.ts", &types, specta_serde::Format)
}
```

Use `safeParse` to handle validation failures explicitly. The string `"false"` fails the boolean check on `done`.

```ts
import * as v from 'valibot';
import { TaskSchema } from './tasks';

const result = v.safeParse(TaskSchema, { title: 'Review', done: 'false' });
if (!result.success) {
  console.log(result.issues);
}
```

Pass the boolean `false` to receive the validated task in `result.output` on success. The [Valibot exporter](https://docs.rs/specta-valibot) also supports generating schemas in separate modules.

The generated validators enforce literal values, integer bounds, nonzero integers, canonical decimal strings, text lengths, and scalar collection constraints. A branded output can require a different input type. A single `v.GenericSchema<T>` would require the caller to supply the brand before decoding. The exporter therefore reports an unsupported brand or structural generic bound through `Error::validation_error()`. Inspect the rejected rule or parameter before choosing a different representation.
