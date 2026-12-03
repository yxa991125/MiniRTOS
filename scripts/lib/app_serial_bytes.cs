using System;
using System.Text;

public sealed class CortexOSSerialByteBuffer
{
    private readonly byte[] bytes = new byte[65536];
    private int count;
    public int Pending { get { return count; } }
    public void Append(byte[] source, int length)
    {
        if (length < 0 || length > source.Length || length > bytes.Length - count)
            throw new InvalidOperationException("APP_SERIAL_BYTES: Pending buffer limit");
        Buffer.BlockCopy(source, 0, bytes, count, length);
        count += length;
    }
    public string NextLine()
    {
        int end = Array.IndexOf(bytes, (byte)10, 0, count);
        if (end < 0) return null;
        string line = Encoding.GetEncoding(28591).GetString(bytes, 0, end);
        count -= end + 1;
        Buffer.BlockCopy(bytes, end + 1, bytes, 0, count);
        return line;
    }
    public string TakeTail()
    {
        string tail = Encoding.GetEncoding(28591).GetString(bytes, 0, count);
        count = 0;
        return tail;
    }
}
