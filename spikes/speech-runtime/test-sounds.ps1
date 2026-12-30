# Speaks four texts into WAV files with a voice of Windows, nothing aloud:
#   powershell -NoProfile -File test-sounds.ps1 -Out <folder>
param($Out)
Add-Type -AssemblyName System.Speech
$f=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000,[System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,[System.Speech.AudioFormat.AudioChannel]::Mono)
$t=@{
 'say-05'='Open the settings page and move the button a little to the left, please, and then show it to me.';
 'say-10'='Um, please run the tests for the host again, and if one of them fails, tell me which file it is in before you change anything.';
 'say-20'='The list of sessions jumps when I scroll up quickly. I think the reason is that the height of each row is measured too late. Can you look at how it is measured, write a test that fails, and then fix it? Do not touch the phone app.';
 'say-40'='Here is what I want for the next update. First, the sidebar should remember its width when I close the window and open it again. Second, when a session ends with an error, show the last three lines of its output in the list, so that I do not have to open it. Third, the search is slow in large folders, so measure it with twenty thousand files before you change anything. After that, write down what you found, with the numbers, and wait for my answer. If something is unclear, choose the simplest way and tell me what you chose at the end. Thank you, that is all for now.'
}
foreach($k in $t.Keys){$s=New-Object System.Speech.Synthesis.SpeechSynthesizer;$s.SetOutputToWaveFile("$Out/$k.wav",$f);$s.Speak($t[$k]);$s.Dispose()}
