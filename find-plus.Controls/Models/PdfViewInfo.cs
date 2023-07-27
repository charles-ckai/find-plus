using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Controls.Models
{
    public class PdfViewInfo : ObservableObject
    {

        public string Path { get; set; }

        public int InitPage { get; set; }
    }
}
