use ort::value::TensorRef;

use super::*;
use crate::engine::Stop;
use crate::pages::Seen;

/// A graph that multiplies by weights of 4 bits and then by some of 8, as the
/// encoder does, by which every system shows that its runtime knows them.
const GRAPH: &[u8] = include_bytes!("tiny.onnx");

/// What it answers for the row below.
const ANSWER: [f32; 8] = [
    -0.6823, 2.3311, -5.163, -3.0945, -4.9397, -1.8859, 3.877, 6.7382,
];

fn answer(session: &mut Session) -> Vec<f32> {
    let row: Vec<f32> = (0..64)
        .map(|at| ((at * 7 % 13) as f32 - 6.0) / 6.0)
        .collect();
    let options = run_and_give_back().unwrap();
    let row = TensorRef::from_array_view(([1_usize, 64], &*row)).unwrap();
    let told = session
        .run_with_options(ort::inputs![row], &options)
        .unwrap();
    told[0].try_extract_tensor::<f32>().unwrap().1.to_vec()
}

fn is_right(given: &[f32]) -> bool {
    // Each processor rounds a little in its own way.
    given.len() == ANSWER.len() && given.iter().zip(ANSWER).all(|(a, b)| (a - b).abs() < 0.05)
}

/// One test, as a process has one runtime.
#[test]
fn a_graph_answers_the_same_as_it_came_and_laid_out_for_this_processor() {
    // A test of the pages counts the whole program's memory on macOS.
    let _alone = crate::pages::ONE_LOOKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let folder = std::env::temp_dir().join(format!("floti-runtime-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (came, laid) = (folder.join("came.onnx"), folder.join("laid.onnx"));
    std::fs::write(&came, GRAPH).unwrap();

    assert!(version().starts_with("1.32.0 "), "{}", version());
    let runtime = Runtime::new().unwrap();
    let mut session = runtime.load(&came, 2, For::Speech).unwrap();
    let given = answer(&mut session);
    assert!(is_right(&given), "{given:?}");

    runtime.lay_out(&came, &laid, "laid.weights").unwrap();
    assert!(
        std::fs::metadata(folder.join("laid.weights"))
            .unwrap()
            .len()
            > 0
    );
    let mut session = runtime.load(&laid, 2, For::Speech).unwrap();
    assert_eq!(answer(&mut session), given);
    // What is taken out of the memory comes back when it is read.
    Seen::default().new_ones();
    assert_eq!(answer(&mut session), given);

    // Told to end before it began, and a file that is no graph.
    let options = Arc::new(run_and_give_back().unwrap());
    options.terminate().unwrap();
    let row = [0.0_f32; 64];
    let row = TensorRef::from_array_view(([1_usize, 64], &row[..])).unwrap();
    assert!(
        session
            .run_with_options(ort::inputs![row], &*options)
            .is_err()
    );
    let stop = Stop::default();
    stop.ask();
    assert_eq!(stop.while_at(|| (), || Some(())), None);
    std::fs::write(&came, &GRAPH[..GRAPH.len() / 2]).unwrap();
    assert!(runtime.load(&came, 1, For::Speech).is_err());

    drop(session);
    std::fs::remove_dir_all(&folder).unwrap();
}
