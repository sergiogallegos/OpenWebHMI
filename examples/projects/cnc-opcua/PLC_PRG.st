PROGRAM PLC_PRG
VAR
    {attribute 'symbol' := 'read'}
    Xmm : LREAL;
    {attribute 'symbol' := 'read'}
    Ymm : LREAL;
    {attribute 'symbol' := 'read'}
    Zmm : LREAL;
    {attribute 'symbol' := 'read'}
    Rpm : DINT;
    {attribute 'symbol' := 'read'}
    Block : DINT;
    {attribute 'symbol' := 'read'}
    PhaseMs : DINT;
    {attribute 'symbol' := 'read'}
    Parts : DINT;
    Previous : TIME;
    NowTime : TIME;
    Started : BOOL;
    Theta : LREAL;
END_VAR

(* Virtual axes only. Time follows the soft PLC clock independently of the HMI. *)
NowTime := TIME();
IF Started THEN
    PhaseMs := PhaseMs + TIME_TO_DINT(NowTime - Previous);
END_IF;
Started := TRUE;
Previous := NowTime;
IF PhaseMs >= 20000 THEN
    Parts := Parts + 1;
    PhaseMs := PhaseMs MOD 20000;
END_IF;

Xmm := 80.0;
Ymm := 40.0;
Zmm := 5.0;
Rpm := 6000;
IF PhaseMs < 2000 THEN
    Block := 10;
    Rpm := PhaseMs * 3;
ELSIF PhaseMs < 4000 THEN
    Block := 20;
    Zmm := 5.0 - DINT_TO_LREAL(PhaseMs - 2000) * 0.0035;
ELSIF PhaseMs < 16000 THEN
    Block := 30;
    Theta := DINT_TO_LREAL(PhaseMs - 4000) * 6.283185307179586 / 12000.0;
    Xmm := 55.0 + 25.0 * COS(Theta);
    Ymm := 40.0 + 25.0 * SIN(Theta);
    Zmm := -2.0;
ELSIF PhaseMs < 18000 THEN
    Block := 40;
    Zmm := -2.0 + DINT_TO_LREAL(PhaseMs - 16000) * 0.0035;
ELSE
    Block := 50;
    Rpm := (20000 - PhaseMs) * 3;
END_IF;
