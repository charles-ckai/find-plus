using find_plus.Common;
using find_plus.Search.Common;
using Syncfusion.OCRProcessor;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search.ImageOcr
{
	public class TessaWraper : Singleton<TessaWraper>,IImageOcr, IDisposable
	{

		private OCRProcessor oCRProcessor;
		public void Dispose()
		{
			oCRProcessor?.Dispose();
		}

		public void Init()
		{
			oCRProcessor = new OCRProcessor();
			//Set OCR language.
			oCRProcessor.Settings.Language = Languages.English + "+" + Languages.Chinese;
			//Set OCR page auto detection rotation.
			oCRProcessor.Settings.PageSegment = PageSegMode.AutoOsd;
			//Perform OCR with input document and tessdata (Language packs).
		}

		public void Process<T>(Bitmap imageStream, ref T result)
		{
			if (result is not null and OCRLayoutResult layoutResult)
			{
				oCRProcessor?.PerformOCR(imageStream, @"Tessdata/", out layoutResult);
			}
			throw new Exception();

		}
	}
}
