using CommunityToolkit.Mvvm.ComponentModel;
using find_plus.Controls.Models;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Controls.ViewModels
{
    public class PdfViewerViewModel : ObservableRecipient
    {
        private Stream filePath;

        public Stream FilePath
        {
            get { return filePath; }
            set { filePath = value; OnPropertyChanged(nameof(FilePath)); }
        }





        public PdfViewInfo InitFile { get; set; }
        public PdfViewerViewModel(PdfViewInfo initFile)
        {
            try
            {
                InitFile = initFile;
                var stream = new MemoryStream();
                using (var fs = new FileStream(initFile.Path, FileMode.Open))
                {
                    fs.CopyTo(stream);
                    stream.Flush();
                    stream.Seek(0, SeekOrigin.Begin);
                }
                FilePath = stream;
            }
            catch (Exception e)
            {

                throw;
            }

         
        }
    }
}
