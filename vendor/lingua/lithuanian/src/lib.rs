/*
 * Copyright © 2020-present Peter M. Stahl pemistahl@gmail.com
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 * http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either expressed or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// Changed by Rondell's tools/lingua-models: models/ngrams.fst keeps only its 1- to 3-grams (what low-accuracy mode
// reads), and there's no test data.
use include_dir::{include_dir, Dir};

pub const LITHUANIAN_MODELS_DIRECTORY: Dir = include_dir!("$CARGO_MANIFEST_DIR/models");
pub const LITHUANIAN_TESTDATA_DIRECTORY: Dir = Dir::new("", &[]);
