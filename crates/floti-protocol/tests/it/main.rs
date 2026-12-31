//! The protocol crate's integration tests, one module per feature, built as one test binary (`it`).
//!
//! Every integration test file is a binary of its own unless it is a
//! module of one: each would link the whole crate again, so one change
//! under `src` would relink every one of them. A module's tests run with
//! `--test it -E 'test(<module>::)'`.

mod agent_plugin;
mod agents_channels;
mod backends;
mod capabilities;
mod capability_delivery;
mod carry;
mod channels;
mod compressed_frames;
mod flow_control;
mod frame_limits;
mod framing;
mod generated_files;
mod ipc_catalogue;
mod major_3_0;
mod major_4_0;
mod minor_2_2;
mod minor_2_3;
mod minor_4_1;
mod minor_4_10;
mod minor_4_11;
mod minor_4_12;
mod minor_4_13;
mod minor_4_14;
mod minor_4_15;
mod minor_4_16;
mod minor_4_17;
mod minor_4_18;
mod minor_4_19;
mod minor_4_2;
mod minor_4_20;
mod minor_4_21;
mod minor_4_22;
mod minor_4_23;
mod minor_4_24;
mod minor_4_25;
mod minor_4_26;
mod minor_4_27;
mod minor_4_28;
mod minor_4_29;
mod minor_4_3;
mod minor_4_30;
mod minor_4_31;
mod minor_4_32;
mod minor_4_33;
mod minor_4_34;
mod minor_4_35;
mod minor_4_36;
mod minor_4_37;
mod minor_4_38;
mod minor_4_39;
mod minor_4_4;
mod minor_4_40;
mod minor_4_41;
mod minor_4_42;
mod minor_4_43;
mod minor_4_44;
mod minor_4_45;
mod minor_4_46;
mod minor_4_47;
mod minor_4_48;
mod minor_4_49;
mod minor_4_5;
mod minor_4_6;
mod minor_4_7;
mod minor_4_8;
mod minor_4_9;
mod noise;
mod previous_minor;
mod session_endings;
mod version_negotiation;
mod version_record;
