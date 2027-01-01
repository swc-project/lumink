Option Strict On

Module Ferry
    Public Function Ticket(ByVal sailing As Date, _
                           Optional bike As Boolean = False) As String
        ' The new fare starts with the first crossing in July.
        Dim fare As Decimal = If(sailing < #7/1/2025#, 4.50D, 5D)
        If bike Then fare += 1.25D
        Return $"Quai ""Est"" — {sailing:HH:mm} · {fare:F2} €"
    End Function
End Module
